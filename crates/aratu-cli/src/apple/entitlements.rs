//! What an app is entitled to. One for the simulator is not signed, so the system reads it from a
//! section of the executable, and without it there is no keychain.

use std::collections::BTreeSet;
use std::fs;

use anyhow::Result;
use plist::{Dictionary, Value};

use crate::project::Project;

pub(super) const DOMAINS: &str = "com.apple.developer.associated-domains";

pub(super) fn link_arguments(project: &Project) -> Result<Vec<String>> {
    let directory = project.target_directory.join("entitlements");
    fs::create_dir_all(&directory)?;
    let file = directory.join(format!("{}.plist", project.identifiers.apple));
    Value::Dictionary(entitlements(project)).to_file_xml(&file)?;
    let section = ["-sectcreate", "__TEXT", "__entitlements"].map(String::from);
    let file = file.display().to_string();
    Ok(section.into_iter().chain([file]).collect())
}

fn entitlements(project: &Project) -> Dictionary {
    let identifier = Value::String(project.identifiers.apple.clone());
    let mut entitlements = Dictionary::new();
    entitlements.insert("application-identifier".into(), identifier.clone());
    entitlements.insert(
        "keychain-access-groups".into(),
        Value::Array(vec![identifier]),
    );
    if !project.web_links.is_empty() {
        entitlements.insert(DOMAINS.into(), domains(project));
    }
    entitlements
}

pub(super) fn domains(project: &Project) -> Value {
    let hosts = project.web_links.iter().map(|link| &link.host);
    let hosts: BTreeSet<_> = hosts.map(|host| format!("applinks:{host}")).collect();
    Value::Array(hosts.into_iter().map(Value::String).collect())
}
