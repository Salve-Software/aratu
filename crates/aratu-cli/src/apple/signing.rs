//! Signs an app with a certificate of Apple and the profile that allows it on phones.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use plist::{Dictionary, Value};

use crate::command::run;
use crate::project::Project;

const IDENTIFIER: &str = "application-identifier";

pub(super) struct Identity {
    certificate: String,
    profile: PathBuf,
}

impl Identity {
    pub(super) fn chosen() -> Result<Option<Self>> {
        let Ok(certificate) = env::var("ARATU_SIGNING_IDENTITY") else {
            return Ok(None);
        };
        let profile = env::var_os("ARATU_PROVISIONING_PROFILE");
        let profile = profile.context("ARATU_PROVISIONING_PROFILE is not set")?;
        Ok(Some(Self {
            certificate,
            profile: profile.into(),
        }))
    }

    pub(super) fn sign(&self, project: &Project, app: &Path, directory: &Path) -> Result<()> {
        let mut decode = Command::new("security");
        let profile = run(decode.args(["cms", "-D", "-i"]).arg(&self.profile))?;
        let entitlements = entitlements(plist::from_bytes(profile.as_bytes())?, project)?;
        fs::copy(&self.profile, app.join("embedded.mobileprovision"))?;

        let file = directory.join(format!("{}-entitlements.plist", project.package));
        Value::Dictionary(entitlements).to_file_xml(&file)?;
        let mut sign = Command::new("codesign");
        sign.args(["--force", "--sign", &self.certificate, "--entitlements"]);
        sign.arg(&file).arg("--generate-entitlement-der").arg(app);
        run(&mut sign).map(drop)
    }
}

fn entitlements(mut profile: Dictionary, project: &Project) -> Result<Dictionary> {
    let name = profile.get("Name").and_then(Value::as_string);
    let name = name.unwrap_or("the provisioning profile").to_owned();
    let entitlements = profile.remove("Entitlements");
    let mut entitlements = entitlements
        .and_then(Value::into_dictionary)
        .with_context(|| format!("{name} has no entitlements"))?;
    let allowed = entitlements.get(IDENTIFIER).and_then(Value::as_string);
    let (team, allowed) = allowed
        .and_then(|allowed| allowed.split_once('.'))
        .with_context(|| format!("{name} is of no app"))?;
    let is_allowed = match allowed.strip_suffix('*') {
        Some(start) => project.identifier.starts_with(start),
        None => project.identifier == allowed,
    };
    if !is_allowed {
        let identifier = &project.identifier;
        bail!("{name} is for {allowed:?}, and this app is {identifier:?}");
    }
    let whole = format!("{team}.{}", project.identifier);
    let groups = vec![Value::String(whole.clone())];
    entitlements.insert(IDENTIFIER.into(), whole.into());
    entitlements.insert("keychain-access-groups".into(), groups.into());
    Ok(entitlements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    fn profile(allowed: &str) -> Dictionary {
        let mut entitlements = Dictionary::new();
        entitlements.insert(IDENTIFIER.into(), allowed.into());
        entitlements.insert("get-task-allow".into(), false.into());
        let mut profile = Dictionary::new();
        profile.insert("Name".into(), "Store".into());
        profile.insert("Entitlements".into(), entitlements.into());
        profile
    }

    #[test]
    fn an_app_is_entitled_to_what_its_profile_allows_and_no_more() {
        let project = project("shopping-list");
        for allowed in [
            "TEAM.com.example.shoppinglist",
            "TEAM.com.example.*",
            "TEAM.*",
        ] {
            let entitlements = entitlements(profile(allowed), &project).expect("allowed");
            let identifier = entitlements.get(IDENTIFIER).and_then(Value::as_string);
            assert_eq!(identifier, Some("TEAM.com.example.shoppinglist"));
            assert!(entitlements.contains_key("get-task-allow"));
        }
    }

    #[test]
    fn the_profile_of_another_app_is_refused_with_both_names() {
        let project = project("shopping-list");
        let refused = entitlements(profile("TEAM.com.example.notes"), &project);
        let reason = refused.expect_err("another app").to_string();
        assert!(reason.contains("com.example.notes") && reason.contains("shoppinglist"));
    }
}
