//! What an app and its extensions are entitled to. One for the simulator is not signed by anybody, so the
//! system reads it from a section of the executable, and without it there is no keychain.

use std::collections::BTreeSet;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::variables::fill;
use super::widgets;
use crate::project::Project;

pub(super) const DOMAINS: &str = "com.apple.developer.associated-domains";
pub(super) const IDENTIFIER: &str = "application-identifier";
pub(super) const KEYCHAIN: &str = "keychain-access-groups";

pub(super) fn of_app(project: &Project, prefix: &str) -> Result<Dictionary> {
    let files = project.embedded.entitlements.iter();
    let identifier = &project.identifiers.apple;
    let mut entitlements = of(files, prefix, identifier)?;
    let domains = domains(project);
    if !domains.is_empty() {
        entitlements.insert(DOMAINS.into(), Value::Array(domains));
    }
    if let Some(group) = widgets::group(project) {
        let groups = entitlements.remove(widgets::GROUPS);
        let mut groups = groups.and_then(Value::into_array).unwrap_or_default();
        groups.push(group.into());
        entitlements.insert(widgets::GROUPS.into(), Value::Array(groups));
    }
    Ok(entitlements)
}

// The group of the app itself is the first, where the keychain writes what names no other.
pub(super) fn of(
    files: impl IntoIterator<Item = impl AsRef<Path>>,
    prefix: &str,
    identifier: &str,
) -> Result<Dictionary> {
    let values = [
        ("AppIdentifierPrefix", prefix),
        ("TeamIdentifierPrefix", prefix),
        ("CFBundleIdentifier", identifier),
        ("PRODUCT_BUNDLE_IDENTIFIER", identifier),
    ];
    let mut all = Dictionary::new();
    for file in files {
        let text = || file.as_ref().display().to_string();
        let asked = Value::from_file(file.as_ref()).with_context(text)?;
        let asked = fill(asked, &values).with_context(text)?;
        all.extend(asked.into_dictionary().with_context(text)?);
    }
    let whole = Value::String(format!("{prefix}{identifier}"));
    let mut groups = vec![whole.clone()];
    if let Some(Value::Array(more)) = all.remove(KEYCHAIN) {
        groups.extend(more.into_iter().filter(|group| *group != whole));
    }
    all.insert(IDENTIFIER.into(), whole);
    all.insert(KEYCHAIN.into(), Value::Array(groups));
    Ok(all)
}

// Cargo links again as the arguments change, so the name of the file tells what is in it.
pub(super) fn link_arguments(directory: &Path, entitlements: Dictionary) -> Result<Vec<String>> {
    let mut written = Vec::new();
    Value::Dictionary(entitlements).to_writer_xml(&mut written)?;
    let mut hasher = DefaultHasher::new();
    written.hash(&mut hasher);
    let file = directory.join(format!("{:016x}.plist", hasher.finish()));
    fs::create_dir_all(directory)?;
    fs::write(&file, written)?;
    let section = ["-sectcreate", "__TEXT", "__entitlements"].map(String::from);
    let file = file.display().to_string();
    Ok(section.into_iter().chain([file]).collect())
}

fn domains(project: &Project) -> Vec<Value> {
    let links = project.web_links.iter();
    let links = links.map(|link| format!("applinks:{}", link.host));
    let passwords = project.sites_with_passwords.iter();
    let passwords = passwords.map(|site| format!("webcredentials:{site}"));
    let all: BTreeSet<_> = links.chain(passwords).collect();
    all.into_iter().map(Value::String).collect()
}
