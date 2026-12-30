//! The bundle of an app: its executable and the `Info.plist`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::sdks::{Sdks, copy};
use super::{OLDEST_IOS, System, assets, extension, languages, privacy, signing, widgets};
use crate::cache::files_in;
use crate::project::{Orientation, Project};
use crate::push;

const IOS_INFO: &[u8] = include_bytes!("../../templates/Info-iOS.plist");
const MACOS_INFO: &[u8] = include_bytes!("../../templates/Info-macOS.plist");

pub(crate) fn create(
    project: &Project,
    executable: &Path,
    (system, profile): (System, &str),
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
    let work = directory.join(format!("{}-assets", project.package));
    assets::add_to_bundle(project, system, &work, &resources, &mut info)?;
    Value::Dictionary(info).to_file_xml(contents.join("Info.plist"))?;
    fs::create_dir_all(&resources)?;
    let told = privacy::manifest(&project.privacy)?;
    Value::Dictionary(told).to_file_xml(resources.join(privacy::FILE))?;
    languages::write(project, &resources)?;
    if system.is_ios() {
        let sdks = Sdks::prepare(project, system)?;
        sdks.add_to(&bundle)?;
        extension::add_all(project, (system, profile), &sdks, &bundle)?;
        add_files(&project.embedded.files, &bundle)?;
    }
    if system == System::Simulator {
        signing::sign_by_name(&bundle)?;
    }
    Ok(bundle)
}

fn add_files(files: &[PathBuf], bundle: &Path) -> Result<()> {
    for file in files {
        let text = || {
            format!(
                "{} is in `files` of [package.metadata.aratu.ios]",
                file.display()
            )
        };
        let place = bundle.join(file.file_name().with_context(text)?);
        if file.is_dir() {
            copy(&files_in(file)?, file, &place)?;
        } else {
            fs::copy(file, place).with_context(text)?;
        }
    }
    Ok(())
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
    languages::add_to(&mut info, project);
    if !project.links.is_empty() {
        info.insert("CFBundleURLTypes".into(), url_types(project));
    }
    if is_ios {
        info.insert("MinimumOSVersion".into(), OLDEST_IOS.into());
        if let Some(ways) = ways_of_a_phone(project.orientation) {
            info.insert("UISupportedInterfaceOrientations".into(), ways);
        }
        if !project.opens.is_empty() {
            let schemes = strings(&project.opens);
            info.insert("LSApplicationQueriesSchemes".into(), schemes);
        }
        if let Some(group) = widgets::group(project) {
            info.insert(widgets::GROUP.into(), group.into());
        }
        let mut own = project.ios_info.clone();
        if system == System::Simulator {
            push::allow_in_a_simulator(project, &mut own);
        }
        for (key, value) in own {
            info.insert(key, plist::to_value(&value)?);
        }
    }
    Ok(info)
}

pub(super) fn information_of_a_framework(
    project: &Project,
    system: System,
    name: &str,
    identifier: &str,
) -> Dictionary {
    let mut info = Dictionary::new();
    for (key, value) in [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleExecutable", name),
        ("CFBundleIdentifier", identifier),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", name),
        ("CFBundlePackageType", "FMWK"),
        ("CFBundleShortVersionString", &project.version.to_string()),
        ("CFBundleVersion", &project.build_number().to_string()),
        ("MinimumOSVersion", OLDEST_IOS),
    ] {
        info.insert(key.into(), value.into());
    }
    let platforms = Value::Array(vec![system.platform().into()]);
    info.insert("CFBundleSupportedPlatforms".into(), platforms);
    info
}

fn ways_of_a_phone(orientation: Orientation) -> Option<Value> {
    let ways: &[&str] = match orientation {
        Orientation::Any => return None,
        Orientation::Portrait => &["Portrait"],
        Orientation::Landscape => &["LandscapeLeft", "LandscapeRight"],
    };
    let ways = ways
        .iter()
        .map(|way| format!("UIInterfaceOrientation{way}"));
    Some(Value::Array(ways.map(Value::String).collect()))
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

    #[test]
    fn an_app_that_stays_upright_does_so_on_a_phone_and_turns_on_a_tablet() {
        let mut project = project("shopping-list");
        let count = |project: &Project, key: &str| {
            let info = information(project, "shopping-list", System::Phone).expect("valid values");
            info.get(key).and_then(Value::as_array).map(Vec::len)
        };
        assert_eq!(count(&project, "UISupportedInterfaceOrientations"), Some(3));
        project.orientation = Orientation::Portrait;
        assert_eq!(count(&project, "UISupportedInterfaceOrientations"), Some(1));
        assert_eq!(
            count(&project, "UISupportedInterfaceOrientations~ipad"),
            Some(4)
        );
    }
}
