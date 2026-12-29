//! Signs an app with a certificate of Apple and the profile that allows it on phones.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use plist::{Dictionary, Value};

use super::entitlements::{self, DOMAINS, IDENTIFIER, KEYCHAIN};
use super::extension;
use crate::command::run;
use crate::project::Project;

const PROFILE_VARIABLE: &str = "ARATU_PROVISIONING_PROFILE";
const OF_THE_PROFILE: [&str; 3] = [
    "beta-reports-active",
    "com.apple.developer.team-identifier",
    "get-task-allow",
];

pub(super) struct Identity {
    certificate: String,
    profiles: Vec<Profile>,
}

struct Profile {
    file: PathBuf,
    name: String,
    team: String,
    allowed: String,
    entitlements: Dictionary,
}

impl Identity {
    pub(super) fn chosen() -> Result<Option<Self>> {
        let Ok(certificate) = env::var("ARATU_SIGNING_IDENTITY") else {
            return Ok(None);
        };
        let files = env::var_os(PROFILE_VARIABLE);
        let files = files.with_context(|| format!("{PROFILE_VARIABLE} is not set"))?;
        let profiles = env::split_paths(&files).map(|file| Profile::read(&file));
        Ok(Some(Self {
            certificate,
            profiles: profiles.collect::<Result<_>>()?,
        }))
    }

    pub(super) fn sign(&self, project: &Project, app: &Path, directory: &Path) -> Result<()> {
        for framework in inside(app, "Frameworks")? {
            let mut sign = self.codesign();
            sign.arg("--preserve-metadata=identifier,flags");
            run(sign.arg(framework))?;
        }
        for made in extension::all_in(app)? {
            let identifier = extension::identifier_in(&made)?;
            let files = extension::entitlements_of(project, &made)?;
            let profile = profile_for(&self.profiles, &identifier)?;
            let asked = entitlements::of(files, &profile.prefix(), &identifier)?;
            self.sign_with(profile, asked, &made, directory)?;
        }
        let profile = profile_for(&self.profiles, &project.identifiers.apple)?;
        let asked = entitlements::of_app(project, &profile.prefix())?;
        self.sign_with(profile, asked, app, directory)
    }

    fn sign_with(
        &self,
        profile: &Profile,
        asked: Dictionary,
        bundle: &Path,
        directory: &Path,
    ) -> Result<()> {
        let entitlements = profile.allow(asked)?;
        fs::copy(&profile.file, bundle.join("embedded.mobileprovision"))?;
        let name = bundle.file_stem().unwrap_or_default().to_string_lossy();
        let file = directory.join(format!("{name}-entitlements.plist"));
        Value::Dictionary(entitlements).to_file_xml(&file)?;
        let mut sign = self.codesign();
        sign.arg("--entitlements").arg(&file);
        run(sign.arg("--generate-entitlement-der").arg(bundle)).map(drop)
    }

    fn codesign(&self) -> Command {
        let mut sign = Command::new("codesign");
        sign.args(["--force", "--sign", &self.certificate]);
        sign
    }
}

pub(super) fn inside(app: &Path, folder: &str) -> Result<Vec<PathBuf>> {
    let folder = app.join(folder);
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut all: Vec<_> = fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    all.sort();
    Ok(all)
}

// The linker signs an executable by a name of its own. The simulator wakes an app that is away by the
// name that it was signed with.
pub(super) fn sign_by_name(bundle: &Path) -> Result<()> {
    let mut sign = Command::new("codesign");
    run(sign.args(["--force", "--sign", "-"]).arg(bundle)).map(drop)
}

impl Profile {
    fn read(file: &Path) -> Result<Self> {
        let mut decode = Command::new("security");
        let profile = run(decode.args(["cms", "-D", "-i"]).arg(file))?;
        Self::of(plist::from_bytes(profile.as_bytes())?, file)
    }

    fn of(mut profile: Dictionary, file: &Path) -> Result<Self> {
        let name = profile.get("Name").and_then(Value::as_string);
        let name = name.unwrap_or("the provisioning profile").to_owned();
        let entitlements = profile.remove("Entitlements");
        let entitlements = entitlements
            .and_then(Value::into_dictionary)
            .with_context(|| format!("{name} has no entitlements"))?;
        let allowed = entitlements.get(IDENTIFIER).and_then(Value::as_string);
        let (team, allowed) = allowed
            .and_then(|allowed| allowed.split_once('.'))
            .map(|(team, allowed)| (team.to_owned(), allowed.to_owned()))
            .with_context(|| format!("{name} is of no app"))?;
        Ok(Self {
            file: file.to_owned(),
            name,
            team,
            allowed,
            entitlements,
        })
    }

    fn prefix(&self) -> String {
        format!("{}.", self.team)
    }

    fn is_for(&self, identifier: &str) -> bool {
        match self.allowed.strip_suffix('*') {
            Some(start) => identifier.starts_with(start),
            None => identifier == self.allowed,
        }
    }

    fn allow(&self, asked: Dictionary) -> Result<Dictionary> {
        let mut allowed = Dictionary::new();
        for key in OF_THE_PROFILE {
            if let Some(value) = self.entitlements.get(key) {
                allowed.insert(key.into(), value.clone());
            }
        }
        for (key, wanted) in asked {
            if key == IDENTIFIER || key == KEYCHAIN {
                allowed.insert(key, wanted);
                continue;
            }
            let given = self.entitlements.get(&key);
            match given.and_then(|given| both(given, wanted)) {
                Some(value) => allowed.insert(key, value),
                None => bail!(
                    "{} does not let the app have {}: turn it on for its identifier, at \
                     developer.apple.com, and make the profile again",
                    self.name,
                    name_of(&key)
                ),
            };
        }
        Ok(allowed)
    }
}

fn name_of(key: &str) -> &str {
    match key {
        DOMAINS => "Associated Domains, for addresses of the web that open it",
        "aps-environment" => "Push Notifications",
        "com.apple.security.application-groups" => "these App Groups",
        other => other,
    }
}

fn both(given: &Value, wanted: Value) -> Option<Value> {
    let is_star = |value: &Value| value.as_string() == Some("*");
    match (given, wanted) {
        (Value::Array(given), Value::Array(wanted)) => {
            let is_given = |value| given.iter().any(|known| is_star(known) || known == value);
            wanted.iter().all(is_given).then_some(Value::Array(wanted))
        }
        (given, wanted) if is_star(given) => Some(wanted),
        (Value::String(given), Value::String(_)) => Some(given.clone().into()),
        (given, wanted) => (*given == wanted).then_some(wanted),
    }
}

fn profile_for<'a>(profiles: &'a [Profile], identifier: &str) -> Result<&'a Profile> {
    let fitting = profiles.iter().filter(|profile| profile.is_for(identifier));
    if let Some(profile) = fitting.max_by_key(|profile| profile.allowed.len()) {
        return Ok(profile);
    }
    let known = profiles.iter();
    let known = known.map(|profile| format!("{} is for {}", profile.name, profile.allowed));
    bail!(
        "no profile for {identifier}: {}. {PROFILE_VARIABLE} takes several, with `:` between them, as an \
         app and each of its extensions have their own",
        known.collect::<Vec<_>>().join(", ")
    )
}

// The team of the account, which is known from the profile alone.
pub(crate) fn team() -> Result<Option<String>> {
    let Some(files) = env::var_os(PROFILE_VARIABLE) else {
        return Ok(None);
    };
    let profile = env::split_paths(&files)
        .next()
        .map(|file| Profile::read(&file));
    Ok(profile.transpose()?.map(|profile| profile.team))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;
    use crate::web_links::WebLink;

    fn profile(allowed: &str, more: &[(&str, Value)]) -> Profile {
        let mut entitlements = Dictionary::new();
        entitlements.insert(IDENTIFIER.into(), allowed.into());
        entitlements.insert("get-task-allow".into(), false.into());
        for (key, value) in more {
            entitlements.insert((*key).into(), value.clone());
        }
        let mut profile = Dictionary::new();
        profile.insert("Name".into(), "Store".into());
        profile.insert("Entitlements".into(), entitlements.into());
        Profile::of(profile, Path::new("store.mobileprovision")).expect("a profile")
    }

    fn rights(profile: &Profile, project: &Project) -> Result<Dictionary> {
        profile_for(std::slice::from_ref(profile), &project.identifiers.apple)?;
        profile.allow(entitlements::of_app(project, &profile.prefix())?)
    }

    #[test]
    fn an_app_is_entitled_to_what_its_profile_allows_and_no_more() {
        let project = project("shopping-list");
        for allowed in [
            "TEAM.com.example.shoppinglist",
            "TEAM.com.example.*",
            "TEAM.*",
        ] {
            let given = profile(allowed, &[("aps-environment", "production".into())]);
            let rights = rights(&given, &project).expect("allowed");
            let identifier = rights.get(IDENTIFIER).and_then(Value::as_string);
            assert_eq!(identifier, Some("TEAM.com.example.shoppinglist"));
            assert!(rights.contains_key("get-task-allow"));
            assert!(!rights.contains_key("aps-environment"), "nobody asked");
        }
    }

    #[test]
    fn a_site_opens_the_app_and_shares_its_passwords_if_its_profile_lets_it() {
        let mut project = project("shopping-list");
        project.web_links = [WebLink::parse("https://example.com").expect("a site")].into();
        project.sites_with_passwords = ["example.com".to_owned()].into();
        let refused = rights(&profile("TEAM.*", &[]), &project).expect_err("no such right");
        assert!(refused.to_string().contains("have Associated Domains"));

        let allowed = rights(&profile("TEAM.*", &[(DOMAINS, "*".into())]), &project);
        let allowed = allowed.expect("allowed");
        let hosts = allowed[DOMAINS].as_array().expect("a list");
        let expected = ["applinks:example.com", "webcredentials:example.com"];
        assert_eq!(hosts, &expected.map(Value::from));
    }

    #[test]
    fn what_a_file_asks_for_is_as_the_profile_has_it() {
        let groups = "com.apple.security.application-groups";
        let list =
            |groups: &[&str]| Value::Array(groups.iter().map(|group| (*group).into()).collect());
        let given = [
            ("aps-environment", "production".into()),
            (groups, list(&["group.a", "group.b"])),
        ];
        let given = profile("TEAM.*", &given);
        let ask = |pairs: Vec<(&str, Value)>| {
            given.allow(
                pairs
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
            )
        };
        let asked = vec![
            ("aps-environment", "development".into()),
            (groups, list(&["group.b"])),
        ];
        let allowed = ask(asked).expect("allowed");
        assert_eq!(allowed["aps-environment"], "production".into());
        assert_eq!(allowed[groups], list(&["group.b"]));
        let refused = ask(vec![(groups, list(&["group.c"]))]).expect_err("of another app");
        assert!(refused.to_string().contains("these App Groups"));
    }

    #[test]
    fn an_app_and_its_extension_each_have_their_profile() {
        let all = [
            "TEAM.*",
            "TEAM.com.example.notes",
            "TEAM.com.example.notes.push",
        ];
        let all = all.map(|allowed| profile(allowed, &[]));
        let chosen =
            |identifier: &str| profile_for(&all, identifier).map(|profile| &*profile.allowed);
        assert_eq!(chosen("com.example.notes").ok(), Some("com.example.notes"));
        assert_eq!(
            chosen("com.example.notes.push").ok(),
            Some("com.example.notes.push")
        );
        assert_eq!(chosen("com.example.notes.widget").ok(), Some("*"));
        let refused = profile_for(&all[1..], "com.example.boats")
            .err()
            .expect("another app");
        let reason = refused.to_string();
        assert!(reason.contains("no profile for com.example.boats"));
        assert!(reason.contains("Store is for com.example.notes.push"));
    }
}
