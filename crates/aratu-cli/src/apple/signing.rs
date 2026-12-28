//! Signs an app with a certificate of Apple and the profile that allows it on phones.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use plist::{Dictionary, Value};

use super::entitlements::{DOMAINS, domains};
use crate::command::run;
use crate::project::Project;

const IDENTIFIER: &str = "application-identifier";
const PROFILE_VARIABLE: &str = "ARATU_PROVISIONING_PROFILE";

pub(super) struct Identity {
    certificate: String,
    profile: PathBuf,
}

impl Identity {
    pub(super) fn chosen() -> Result<Option<Self>> {
        let Ok(certificate) = env::var("ARATU_SIGNING_IDENTITY") else {
            return Ok(None);
        };
        let profile = env::var_os(PROFILE_VARIABLE);
        let profile = profile.with_context(|| format!("{PROFILE_VARIABLE} is not set"))?;
        Ok(Some(Self {
            certificate,
            profile: profile.into(),
        }))
    }

    pub(super) fn sign(&self, project: &Project, app: &Path, directory: &Path) -> Result<()> {
        let entitlements = entitlements(read(&self.profile)?, project)?;
        fs::copy(&self.profile, app.join("embedded.mobileprovision"))?;

        let file = directory.join(format!("{}-entitlements.plist", project.package));
        Value::Dictionary(entitlements).to_file_xml(&file)?;
        let mut sign = Command::new("codesign");
        sign.args(["--force", "--sign", &self.certificate, "--entitlements"]);
        sign.arg(&file).arg("--generate-entitlement-der").arg(app);
        run(&mut sign).map(drop)
    }
}

// The linker signs an executable by a name of its own. The simulator wakes an app that is away by the
// name that it was signed with.
pub(super) fn sign_by_name(app: &Path) -> Result<()> {
    let mut sign = Command::new("codesign");
    run(sign.args(["--force", "--sign", "-"]).arg(app)).map(drop)
}

fn read(profile: &Path) -> Result<Dictionary> {
    let mut decode = Command::new("security");
    let profile = run(decode.args(["cms", "-D", "-i"]).arg(profile))?;
    Ok(plist::from_bytes(profile.as_bytes())?)
}

// The team of the account, which is known from the profile alone.
pub(crate) fn team() -> Result<Option<String>> {
    let Some(profile) = env::var_os(PROFILE_VARIABLE) else {
        return Ok(None);
    };
    let profile = read(Path::new(&profile))?;
    let entitlements = profile
        .get("Entitlements")
        .and_then(Value::as_dictionary)
        .and_then(|entitlements| entitlements.get(IDENTIFIER))
        .and_then(Value::as_string);
    let team = entitlements.and_then(|identifier| identifier.split('.').next());
    Ok(team.map(Into::into))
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
    let identifier = &project.identifiers.apple;
    let is_allowed = match allowed.strip_suffix('*') {
        Some(start) => identifier.starts_with(start),
        None => identifier == allowed,
    };
    if !is_allowed {
        bail!("{name} is for {allowed:?}, and this app is {identifier:?}");
    }
    let whole = format!("{team}.{identifier}");
    let groups = vec![Value::String(whole.clone())];
    entitlements.insert(IDENTIFIER.into(), whole.into());
    entitlements.insert("keychain-access-groups".into(), groups.into());
    let may_have_domains = entitlements.remove(DOMAINS).is_some();
    if !project.web_links.is_empty() {
        if !may_have_domains {
            bail!(
                "{name} does not let addresses of the web open the app: turn on Associated Domains for its \
                 identifier, at developer.apple.com, and make the profile again"
            );
        }
        entitlements.insert(DOMAINS.into(), domains(project));
    }
    Ok(entitlements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;
    use crate::web_links::WebLink;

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
    fn a_site_opens_the_app_if_its_profile_lets_it() {
        let mut project = project("shopping-list");
        let mut profile = profile("TEAM.*");
        project.web_links = [WebLink::parse("https://example.com").expect("a site")].into();
        let refused = entitlements(profile.clone(), &project).expect_err("no such right");
        assert!(refused.to_string().contains("turn on Associated Domains"));

        let rights = profile.get_mut("Entitlements").expect("rights");
        let rights = rights.as_dictionary_mut().expect("a dictionary");
        rights.insert(DOMAINS.into(), "*".into());
        let allowed = entitlements(profile.clone(), &project).expect("allowed");
        let hosts = allowed[DOMAINS].as_array().expect("a list");
        assert_eq!(hosts, &[Value::from("applinks:example.com")]);
        project.web_links.clear();
        let without = entitlements(profile, &project).expect("allowed");
        assert!(!without.contains_key(DOMAINS), "a star is no site");
    }

    #[test]
    fn the_profile_of_another_app_is_refused_with_both_names() {
        let project = project("shopping-list");
        let refused = entitlements(profile("TEAM.com.example.notes"), &project);
        let reason = refused.expect_err("another app").to_string();
        assert!(reason.contains("com.example.notes") && reason.contains("shoppinglist"));
    }
}
