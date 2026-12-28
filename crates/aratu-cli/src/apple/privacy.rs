//! What an app tells Apple of the data that it collects, and why it calls some functions of the system.
//! App Store Connect refuses an app that calls one without a reason.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use crate::command::run;
use crate::output::warn;

pub(super) const FILE: &str = "PrivacyInfo.xcprivacy";

const OF_THE_FRAMEWORK: &[u8] = include_bytes!("../../templates/PrivacyInfo.xcprivacy");
const USES: &str = "NSPrivacyAccessedAPITypes";
const CATEGORY: &str = "NSPrivacyAccessedAPIType";
const REASONS: &str = "NSPrivacyAccessedAPITypeReasons";

const FUNCTIONS: [(&str, &[&str]); 3] = [
    (
        "NSPrivacyAccessedAPICategoryFileTimestamp",
        &[
            "stat",
            "fstat",
            "lstat",
            "fstatat",
            "getattrlist",
            "fgetattrlist",
            "getattrlistat",
            "getattrlistbulk",
        ],
    ),
    (
        "NSPrivacyAccessedAPICategorySystemBootTime",
        &["mach_absolute_time"],
    ),
    (
        "NSPrivacyAccessedAPICategoryDiskSpace",
        &["statfs", "fstatfs", "statvfs", "fstatvfs"],
    ),
];

pub(super) fn manifest(own: &[PathBuf]) -> Result<Dictionary> {
    let mut all: Dictionary = plist::from_bytes(OF_THE_FRAMEWORK)?;
    for file in own {
        add_file(&mut all, file)?;
    }
    Ok(all)
}

pub(super) fn add_file(all: &mut Dictionary, file: &Path) -> Result<()> {
    let more: Dictionary = plist::from_file(file).with_context(|| file.display().to_string())?;
    add(all, more);
    Ok(())
}

fn add(all: &mut Dictionary, more: Dictionary) {
    for (key, value) in more {
        let both = match (all.remove(&key), value) {
            (Some(Value::Array(mut known)), Value::Array(others)) => {
                for other in others {
                    add_entry(&mut known, other);
                }
                Value::Array(known)
            }
            (Some(Value::Boolean(is_so)), Value::Boolean(is_also)) => (is_so || is_also).into(),
            (_, value) => value,
        };
        all.insert(key, both);
    }
}

fn add_entry(known: &mut Vec<Value>, other: Value) {
    let category = category_of(&other).map(str::to_owned);
    let mut same = known
        .iter_mut()
        .filter(|entry| category_of(entry).is_some());
    let same = same.find(|entry| category_of(entry) == category.as_deref());
    let reasons = same.and_then(|entry| entry.as_dictionary_mut()?.get_mut(REASONS));
    match reasons.and_then(Value::as_array_mut) {
        Some(reasons) => {
            let more = other.as_dictionary().and_then(|other| other.get(REASONS));
            let more = more.and_then(Value::as_array).into_iter().flatten();
            let new = more.filter(|reason| !reasons.contains(reason)).cloned();
            let new: Vec<_> = new.collect();
            reasons.extend(new);
        }
        None => known.push(other),
    }
}

fn category_of(entry: &Value) -> Option<&str> {
    entry.as_dictionary()?.get(CATEGORY)?.as_string()
}

pub(super) fn check(executable: &Path, manifest: &Dictionary) -> Result<()> {
    let imported = run(Command::new("xcrun").args(["nm", "-u"]).arg(executable))?;
    for (function, category) in without_reason(&imported, manifest) {
        warn(
            "Privacy",
            format!(
                "App Store Connect asks why the app calls `{function}`: give {category} a reason \
                 in a {FILE} of your own, and its path to `privacy` in [package.metadata.aratu.ios]"
            ),
        );
    }
    Ok(())
}

fn without_reason(imported: &str, manifest: &Dictionary) -> Vec<(&'static str, &'static str)> {
    let imported: Vec<&str> = imported.lines().map(str::trim).collect();
    let uses = manifest.get(USES).and_then(Value::as_array);
    let told: Vec<&str> = uses.into_iter().flatten().filter_map(category_of).collect();
    let untold = FUNCTIONS
        .iter()
        .filter(|(category, _)| !told.contains(category));
    let calls = |function: &&&str| imported.contains(&&*format!("_{function}"));
    let used = untold.filter_map(|(category, functions)| {
        let function = functions.iter().find(calls)?;
        Some((*function, *category))
    });
    used.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(manifest: &str) -> Dictionary {
        let whole = format!("<plist version=\"1.0\"><dict>{manifest}</dict></plist>");
        plist::from_bytes(whole.as_bytes()).expect("a manifest")
    }

    fn use_of(category: &str, reason: &str) -> String {
        format!(
            "<dict><key>{CATEGORY}</key><string>NSPrivacyAccessedAPICategory{category}</string>\
             <key>{REASONS}</key><array><string>{reason}</string></array></dict>"
        )
    }

    #[test]
    fn what_an_app_tells_is_added_to_what_the_framework_tells() {
        let mut all = manifest(&[]).expect("that of the framework");
        let uses = [("FileTimestamp", "3B52.1"), ("UserDefaults", "CA92.1")];
        let uses = uses.map(|(category, reason)| use_of(category, reason));
        let own = format!(
            "<key>NSPrivacyTracking</key><true/><key>{USES}</key><array>{}</array>",
            uses.concat()
        );
        add(&mut all, read(&own));
        assert_eq!(all.get("NSPrivacyTracking"), Some(&true.into()));
        let uses = all.get(USES).and_then(Value::as_array).expect("a list");
        let reasons = uses.iter().map(|entry| {
            let entry = entry.as_dictionary().expect("an entry");
            let reasons = entry.get(REASONS).and_then(Value::as_array);
            let reasons = reasons.expect("reasons").iter();
            reasons.filter_map(Value::as_string).collect::<Vec<_>>()
        });
        let expected = [vec!["C617.1", "3B52.1"], vec!["CA92.1"]];
        assert_eq!(reasons.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_function_that_needs_a_reason_and_has_none_is_told() {
        let imported = "\n      _stat\n     _statfs\n   _mach_absolute_time_of_mine\n";
        let told = without_reason(imported, &manifest(&[]).expect("that of the framework"));
        assert_eq!(told, [("statfs", "NSPrivacyAccessedAPICategoryDiskSpace")]);
        let own = format!(
            "<key>{USES}</key><array>{}</array>",
            use_of("DiskSpace", "E174.1")
        );
        let told = without_reason(imported, &read(&own));
        assert_eq!(
            told,
            [("stat", "NSPrivacyAccessedAPICategoryFileTimestamp")]
        );
    }
}
