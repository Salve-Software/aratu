//! The app as an `.xcframework`. An app in Swift or Objective-C shows it with its `AratuViewController`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use plist::{Dictionary, Value};

use super::{OLDEST_IOS, System, privacy};
use crate::cargo::{Output, Toolchain};
use crate::command::run;
use crate::output::status;
use crate::project::Project;

const CONTROLLER: &str = "AratuViewController";
const FEATURE: &str = "aratu/hosted";

struct Slice {
    framework: PathBuf,
    symbols: PathBuf,
}

pub(crate) fn build(project: &Project, profile: &str) -> Result<PathBuf> {
    check_name(&project.framework)?;
    let mut create = Command::new("xcodebuild");
    create.arg("-create-xcframework");
    for system in [System::Phone, System::Simulator] {
        let Slice { framework, symbols } = build_for(project, system, profile)?;
        create.arg("-framework").arg(&framework);
        if symbols.exists() {
            create.arg("-debug-symbols").arg(fs::canonicalize(symbols)?);
        }
    }
    let made = directory_of(project).join(format!("{}.xcframework", project.framework));
    if made.exists() {
        fs::remove_dir_all(&made)?;
    }
    run(create.arg("-output").arg(&made))?;
    status("Info.plist", needs(project));
    Ok(made)
}

fn directory_of(project: &Project) -> PathBuf {
    project.target_directory.join("framework")
}

fn sdk_of(system: System) -> (&'static str, &'static str) {
    if system == System::Phone {
        ("iphoneos", "iPhoneOS")
    } else {
        ("iphonesimulator", "iPhoneSimulator")
    }
}

fn check_name(name: &str) -> Result<()> {
    let mut sdk = Command::new("xcrun");
    let sdk = run(sdk.args(["--sdk", "iphoneos", "--show-sdk-path"]))?;
    let frameworks = Path::new(sdk.trim()).join("System/Library/Frameworks");
    let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    if name.is_empty() || !name.chars().all(is_name) {
        bail!("{name:?} is no name for a framework: it has letters and digits");
    }
    if frameworks.join(format!("{name}.framework")).exists() {
        bail!(
            "`import {name}` is a framework of Apple. Give this one another name, with \
             `framework` in [package.metadata.aratu.ios]"
        );
    }
    Ok(())
}

fn build_for(project: &Project, system: System, profile: &str) -> Result<Slice> {
    let objects = compile_controller(project, system)?;
    let toolchain = Toolchain {
        features: vec![FEATURE],
        link_arguments: link_arguments(&project.framework, &objects),
        ..system.toolchain(project)?
    };
    let library = toolchain.build_for_release(project, Output::Library, profile)?;
    let directory = library.parent().unwrap_or(Path::new("."));
    let framework = directory.join(format!("{}.framework", project.framework));
    if framework.exists() {
        fs::remove_dir_all(&framework)?;
    }
    write(project, system, &library, &framework)?;
    Ok(Slice {
        framework,
        symbols: symbols_of(&library),
    })
}

fn symbols_of(library: &Path) -> PathBuf {
    let mut symbols = library.to_owned();
    symbols.as_mut_os_string().push(".dSYM");
    symbols
}

fn compile_controller(project: &Project, system: System) -> Result<Vec<PathBuf>> {
    let (sdk, _) = sdk_of(system);
    let target = if system == System::Phone {
        format!("arm64-apple-ios{OLDEST_IOS}")
    } else {
        let processor = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86_64"
        };
        format!("{processor}-apple-ios{OLDEST_IOS}-simulator")
    };
    let work = directory_of(project).join(sdk);
    fs::create_dir_all(&work)?;
    let mut objects = Vec::new();
    for source in sources(project, "m")? {
        let object = work.join(source.with_extension("o").file_name().unwrap_or_default());
        let mut clang = Command::new("xcrun");
        clang.args(["-sdk", sdk, "clang", "-target", &target]);
        clang.args(["-fobjc-arc", "-fmodules", "-Os", "-c"]);
        run(clang.arg(&source).arg("-o").arg(&object))?;
        objects.push(object);
    }
    Ok(objects)
}

fn sources(project: &Project, extension: &str) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for directory in &project.objc {
        let files = fs::read_dir(directory).with_context(|| directory.display().to_string())?;
        found.extend(files.flatten().map(|entry| entry.path()));
    }
    found.retain(|file| file.extension().is_some_and(|known| known == extension));
    found.sort();
    if found.is_empty() {
        bail!("this version of `aratu` has no `{CONTROLLER}`: update the framework");
    }
    Ok(found)
}

fn link_arguments(name: &str, objects: &[PathBuf]) -> Vec<String> {
    let objects = objects.iter().map(|object| object.display().to_string());
    let exported = ["CLASS", "METACLASS"]
        .map(|kind| format!("-Wl,-exported_symbol,_OBJC_{kind}_$_{CONTROLLER}"));
    let place = format!("-Wl,-install_name,@rpath/{name}.framework/{name}");
    objects.chain(exported).chain([place]).collect()
}

fn write(project: &Project, system: System, library: &Path, framework: &Path) -> Result<()> {
    let name = &project.framework;
    let [headers, modules] = ["Headers", "Modules"].map(|folder| framework.join(folder));
    fs::create_dir_all(&headers)?;
    fs::create_dir_all(&modules)?;
    let binary = framework.join(name);
    fs::copy(library, &binary)?;
    run(Command::new("xcrun")
        .args(["strip", "-x", "-S"])
        .arg(&binary))?;
    let header = format!("{CONTROLLER}.h");
    let own = sources(project, "h")?.into_iter();
    let mut own = own.filter(|file| file.ends_with(&header));
    fs::copy(own.next().context("no header")?, headers.join(&header))?;
    let umbrella = format!("#import <{name}/{header}>\n");
    fs::write(headers.join(format!("{name}.h")), umbrella)?;
    fs::write(modules.join("module.modulemap"), module_map(name))?;
    let info = Value::Dictionary(information(project, system));
    info.to_file_xml(framework.join("Info.plist"))?;
    let told = Value::Dictionary(privacy::manifest(&project.privacy)?);
    Ok(told.to_file_xml(framework.join(privacy::FILE))?)
}

fn module_map(name: &str) -> String {
    format!(
        "framework module {name} {{\n    umbrella header \"{name}.h\"\n    export *\n    \
         module * {{ export * }}\n}}\n"
    )
}

fn information(project: &Project, system: System) -> Dictionary {
    let (_, platform) = sdk_of(system);
    let name = &project.framework;
    let mut info = Dictionary::new();
    for (key, value) in [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleExecutable", name),
        ("CFBundleIdentifier", &project.identifiers.apple),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", name),
        ("CFBundlePackageType", "FMWK"),
        ("CFBundleShortVersionString", &project.version.to_string()),
        ("CFBundleVersion", &project.build_number().to_string()),
        ("MinimumOSVersion", OLDEST_IOS),
    ] {
        info.insert(key.into(), value.into());
    }
    let platforms = Value::Array(vec![platform.into()]);
    info.insert("CFBundleSupportedPlatforms".into(), platforms);
    info
}

fn needs(project: &Project) -> String {
    let refresh = "CADisableMinimumFrameDurationOnPhone, set to true";
    let mut keys = vec![refresh.to_owned()];
    keys.extend(project.ios_info.keys().cloned());
    if !project.opens.is_empty() {
        let schemes: Vec<&str> = project.opens.iter().map(String::as_str).collect();
        keys.push(format!(
            "LSApplicationQueriesSchemes, with {}",
            schemes.join(", ")
        ));
    }
    format!("of the app that shows it has {}", keys.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn a_framework_is_found_by_its_name_in_the_app_that_has_it() {
        let project = project("shopping-list");
        let arguments = link_arguments(&project.framework, &["a/Controller.o".into()]);
        assert_eq!(arguments[0], "a/Controller.o");
        assert!(
            arguments.contains(&"-Wl,-exported_symbol,_OBJC_CLASS_$_AratuViewController".into())
        );
        let place = "-Wl,-install_name,@rpath/ShoppingList.framework/ShoppingList";
        assert_eq!(arguments.last().map(String::as_str), Some(place));
        assert!(module_map("ShoppingList").starts_with("framework module ShoppingList {\n"));
        let info = information(&project, System::Phone);
        let text = |key: &str| info.get(key).and_then(Value::as_string);
        assert_eq!(text("CFBundleExecutable"), Some("ShoppingList"));
        assert_eq!(text("CFBundlePackageType"), Some("FMWK"));
        assert_eq!(text("MinimumOSVersion"), Some(OLDEST_IOS));
    }

    #[test]
    fn who_builds_it_is_told_what_the_other_app_has_to_say() {
        let mut project = project("shopping-list");
        let scan = serde_json::json!("To scan a code");
        let key = "NSCameraUsageDescription";
        project.ios_info.insert(key.into(), scan);
        project.opens.insert("maps".into());
        let told = needs(&project);
        assert!(told.contains("CADisableMinimumFrameDurationOnPhone, set to true; NSCamera"));
        assert!(
            told.ends_with("LSApplicationQueriesSchemes, with maps"),
            "{told}"
        );
    }

    #[test]
    fn the_name_of_a_framework_of_apple_is_refused() {
        if !cfg!(target_os = "macos") {
            return;
        }
        assert!(check_name("ShoppingList").is_ok());
        let told = check_name("Photos")
            .expect_err("a framework of Apple")
            .to_string();
        assert!(told.contains("[package.metadata.aratu.ios]"));
        assert!(check_name("Compras do mês").is_err());
    }
}
