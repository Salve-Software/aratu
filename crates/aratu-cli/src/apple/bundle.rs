//! The bundle of an app: its executable and the `Info.plist`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::icon;
use crate::Platform;
use crate::project::Project;

const IOS_INFO: &[u8] = include_bytes!("../../templates/Info-iOS.plist");
const MACOS_INFO: &[u8] = include_bytes!("../../templates/Info-macOS.plist");

pub(crate) fn create(
    project: &Project,
    executable: &Path,
    platform: Platform,
    directory: &Path,
) -> Result<PathBuf> {
    let bundle = directory.join(format!("{}.app", project.package));
    if bundle.exists() {
        fs::remove_dir_all(&bundle)?;
    }
    let (contents, executables, resources) = match platform {
        Platform::Desktop => (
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
    let mut info = information(project, &name.to_string_lossy(), platform)?;
    if let Some(source) = &project.icon {
        let work = directory.join(format!("{}-icon", project.package));
        icon::add_to_bundle(source, platform, &work, &resources, &mut info)?;
    }
    Value::Dictionary(info).to_file_xml(contents.join("Info.plist"))?;
    Ok(bundle)
}

fn information(project: &Project, executable: &str, platform: Platform) -> Result<Dictionary> {
    let is_ios = platform == Platform::Ios;
    let template = if is_ios { IOS_INFO } else { MACOS_INFO };
    let mut info: Dictionary = plist::from_bytes(template)?;
    let version = project.version.to_string();
    for (key, value) in [
        ("CFBundleExecutable", executable),
        ("CFBundleIdentifier", &project.identifier),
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
        for (key, value) in &project.ios_info {
            info.insert(key.clone(), plist::to_value(value)?);
        }
    }
    Ok(info)
}

fn url_types(project: &Project) -> Value {
    let schemes = project.links.iter().cloned().map(Value::String);
    let mut links = Dictionary::new();
    links.insert("CFBundleURLName".into(), project.identifier.clone().into());
    links.insert("CFBundleURLSchemes".into(), Value::Array(schemes.collect()));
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
        let info = information(&project, "shopping-list", Platform::Ios).expect("valid values");
        let text = |key: &str| info.get(key).and_then(Value::as_string);
        assert_eq!(text("CFBundleName"), Some("Shopping List"));
        assert_eq!(text("CFBundleIdentifier"), Some("com.example.shoppinglist"));
        assert_eq!(text("NSCameraUsageDescription"), Some("To scan a code"));
        assert_eq!(text("MinimumOSVersion"), Some("16.0"), "from the template");
        assert!(format!("{:?}", info.get("CFBundleURLTypes")).contains("shopping"));
    }
}
