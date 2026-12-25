//! The bundle of an app: its executable and the `Info.plist`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::{OLDEST_IOS, System, icon};
use crate::project::Project;

const IOS_INFO: &[u8] = include_bytes!("../../templates/Info-iOS.plist");
const MACOS_INFO: &[u8] = include_bytes!("../../templates/Info-macOS.plist");

pub(crate) fn create(
    project: &Project,
    executable: &Path,
    system: System,
    directory: &Path,
) -> Result<PathBuf> {
    let bundle = directory.join(format!("{}.app", project.package));
    if bundle.exists() {
        fs::remove_dir_all(&bundle)?;
    }
    let (contents, executables, resources) = match system {
        System::Mac => (
            bundle.join("Contents"),
            bundle.join("Contents/MacOS"),
            bundle.join("Contents/Resources"),
        ),
        _ => (bundle.clone(), bundle.clone(), bundle.clone()),
    };
    fs::create_dir_all(&executables)?;
    let name = executable
        .file_name()
        .context("the executable has a name")?;
    fs::copy(executable, executables.join(name))?;
    let mut info = information(project, &name.to_string_lossy(), system)?;
    if let Some(source) = &project.icon {
        let work = directory.join(format!("{}-icon", project.package));
        icon::add_to_bundle(source, system, &work, &resources, &mut info)?;
    }
    Value::Dictionary(info).to_file_xml(contents.join("Info.plist"))?;
    Ok(bundle)
}

fn information(project: &Project, executable: &str, system: System) -> Result<Dictionary> {
    let is_ios = system.is_ios();
    let template = if is_ios { IOS_INFO } else { MACOS_INFO };
    let mut info: Dictionary = plist::from_bytes(template)?;
    let version = project.version.to_string();
    for (key, value) in [
        ("CFBundleExecutable", executable),
        ("CFBundleIdentifier", &project.identifiers.apple),
        ("CFBundleName", &project.name),
        ("CFBundleDisplayName", &project.name),
        ("CFBundleShortVersionString", &version),
        ("CFBundleVersion", &project.build_number().to_string()),
    ] {
        info.insert(key.into(), value.into());
    }
    if !project.links.is_empty() {
        info.insert("CFBundleURLTypes".into(), url_types(project));
    }
    if is_ios {
        info.insert("MinimumOSVersion".into(), OLDEST_IOS.into());
        if !project.opens.is_empty() {
            let schemes = strings(&project.opens);
            info.insert("LSApplicationQueriesSchemes".into(), schemes);
        }
        for (key, value) in &project.ios_info {
            info.insert(key.clone(), plist::to_value(value)?);
        }
    }
    Ok(info)
}

fn strings(all: &BTreeSet<String>) -> Value {
    Value::Array(all.iter().cloned().map(Value::String).collect())
}

fn url_types(project: &Project) -> Value {
    let mut links = Dictionary::new();
    let name = project.identifiers.apple.clone();
    links.insert("CFBundleURLName".into(), name.into());
    links.insert("CFBundleURLSchemes".into(), strings(&project.links));
    Value::Array(vec![Value::Dictionary(links)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn the_information_has_the_project_and_its_additions() {
        let mut project = project("shopping-list");
        let scan = serde_json::json!("To scan a code");
        project
            .ios_info
            .insert("NSCameraUsageDescription".into(), scan);

        project.links.insert("shopping".into());
        project.opens.insert("maps".into());
        let info = information(&project, "shopping-list", System::Simulator).expect("valid values");
        let text = |key: &str| info.get(key).and_then(Value::as_string);
        assert_eq!(text("CFBundleName"), Some("Shopping List"));
        assert_eq!(text("CFBundleIdentifier"), Some("com.example.shoppinglist"));
        assert_eq!(text("NSCameraUsageDescription"), Some("To scan a code"));
        assert_eq!(text("CFBundlePackageType"), Some("APPL"), "of the template");
        assert!(format!("{:?}", info.get("CFBundleURLTypes")).contains("shopping"));
        let opens = info.get("LSApplicationQueriesSchemes");
        assert!(format!("{opens:?}").contains("maps"));
    }
}
