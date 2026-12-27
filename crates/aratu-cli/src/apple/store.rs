//! Signs an app for phones and packs it in the `.ipa` that App Store Connect takes.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use plist::Dictionary;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::privacy;
use super::signing::Identity;
use crate::cache::files_in;
use crate::command::run;
use crate::output::warn;
use crate::project::Project;

pub(super) fn pack(project: &Project, app: &Path, directory: &Path) -> Result<PathBuf> {
    add_versions(&app.join("Info.plist"))?;
    let told: Dictionary = plist::from_file(app.join(privacy::FILE))?;
    privacy::check(&app.join(&project.package), &told)?;
    match Identity::chosen()? {
        Some(identity) => identity.sign(project, app, directory)?,
        None => warn(
            "Unsigned",
            "phones and App Store Connect ask for a signature: set ARATU_SIGNING_IDENTITY and \
             ARATU_PROVISIONING_PROFILE",
        ),
    }
    let package = directory.join(format!("{}.ipa", project.package));
    let mut archive = ZipWriter::new(File::create(&package)?);
    let root = app.parent().unwrap_or(directory);
    for file in files_in(app)? {
        let is_executable = file.file_name() == Some(project.package.as_ref());
        let mode = if is_executable { 0o755 } else { 0o644 };
        let options = SimpleFileOptions::default().unix_permissions(mode);
        let place = Path::new("Payload").join(file.strip_prefix(root)?);
        archive.start_file(place.to_string_lossy(), options)?;
        io::copy(&mut File::open(&file)?, &mut archive)?;
    }
    archive.finish()?;
    Ok(package)
}

// App Store Connect refuses an app that does not tell the versions of the tools that made it.
fn add_versions(info: &Path) -> Result<()> {
    let ask = |program: &str, arguments: &[&str]| -> Result<String> {
        let answer = run(Command::new(program).args(arguments))?;
        Ok(answer.trim().to_owned())
    };
    let sdk = ask("xcrun", &["--sdk", "iphoneos", "--show-sdk-version"])?;
    let sdk_build = ask("xcrun", &["--sdk", "iphoneos", "--show-sdk-build-version"])?;
    let (xcode, xcode_build) = xcode_versions(&ask("xcodebuild", &["-version"])?)?;
    let system_build = ask("sw_vers", &["-buildVersion"])?;

    let mut contents: Dictionary = plist::from_file(info)?;
    let platforms = vec![plist::Value::String("iPhoneOS".into())];
    contents.insert("CFBundleSupportedPlatforms".into(), platforms.into());
    for (key, value) in [
        ("BuildMachineOSBuild", system_build),
        ("DTCompiler", "com.apple.compilers.llvm.clang.1_0".into()),
        ("DTPlatformBuild", sdk_build.clone()),
        ("DTPlatformName", "iphoneos".into()),
        ("DTPlatformVersion", sdk.clone()),
        ("DTSDKBuild", sdk_build),
        ("DTSDKName", format!("iphoneos{sdk}")),
        ("DTXcode", xcode),
        ("DTXcodeBuild", xcode_build),
    ] {
        contents.insert(key.into(), value.into());
    }
    plist::to_file_binary(info, &contents)?;
    Ok(())
}

// `Xcode 27.1` and `Build version 27A9275`, of which the first is written `2710`.
fn xcode_versions(told: &str) -> Result<(String, String)> {
    let last_word = |line: Option<&str>| line?.split_whitespace().next_back().map(str::to_owned);
    let mut lines = told.lines();
    let version = last_word(lines.next()).context("Xcode does not tell its version")?;
    let build = last_word(lines.next()).context("Xcode does not tell its build")?;
    let mut numbers = version.split('.').map(|number| number.parse().unwrap_or(0));
    let mut next = || numbers.next().unwrap_or(0_u32);
    let (major, minor, patch) = (next(), next(), next());
    Ok((format!("{major:02}{minor}{patch}"), build))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_of_xcode_is_a_number_of_four_digits() {
        let version = |told: &str| xcode_versions(told).expect("two versions").0;
        assert_eq!(version("Xcode 27.1\nBuild version 27A9275"), "2710");
        assert_eq!(version("Xcode 16.4.1\nBuild version 16F6"), "1641");
        assert_eq!(version("Xcode 9\nBuild version 9A1"), "0900");
        assert!(xcode_versions("xcode-select: error").is_err());
    }
}
