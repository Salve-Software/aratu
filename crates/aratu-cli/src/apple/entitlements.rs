//! What an app of the simulator is entitled to. It is not signed, so the system reads it from a
//! section of the executable, and without it there is no keychain.

use std::fs;

use anyhow::Result;
use plist::{Dictionary, Value};

use crate::project::Project;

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
    entitlements
}
