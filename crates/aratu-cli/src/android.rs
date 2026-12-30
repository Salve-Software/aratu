//! Android: the toolchain of cargo, the APK, the bundle, and the library for another app.

mod aar;
mod apk;
mod bundle;
mod code;
pub(crate) mod device;
mod firebase;
mod languages;
mod launch;
mod manifest;
mod package;
mod passwords;
mod resources;
pub(crate) mod sdk;
mod sdks;
mod signing;
mod widgets;
mod xml;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use crate::cargo::{Output, Toolchain};
use crate::command::run;
use crate::project::Project;
use crate::{Destination, order, sqlite, symbols};

use package::Contents;
use sdk::{Sdk, tool};
use signing::Key;

const FEATURE_OF_A_LIBRARY: &str = "aratu/hosted";
const MIN_SDK: u32 = 30;
const TARGET_SDK: u32 = 36;
// It is ten times as large as the code, and all of it would be installed.
const DEBUG_INFO: &str = "profile.dev.strip='debuginfo'";
// Devices with pages of 16 KB do not load libraries aligned to 4.
const PAGE_SIZE: &str = "-Wl,-z,max-page-size=16384";

pub(crate) const ARM: &str = "aarch64-linux-android";
const INTEL: &str = "x86_64-linux-android";

fn abi_of(target: &str) -> &'static str {
    if target == INTEL {
        "x86_64"
    } else {
        "arm64-v8a"
    }
}

fn linker(sdk: &Sdk, target: &str) -> Result<PathBuf> {
    Ok(tool(&sdk.compilers()?, &format!("{target}{MIN_SDK}-clang")))
}

fn toolchain(target: &'static str) -> Result<Toolchain> {
    let sdk = Sdk::find()?;
    let (compilers, clang) = (sdk.compilers()?, linker(&sdk, target)?);
    let variable = target.replace('-', "_");
    Ok(Toolchain {
        target: Some(target),
        config: vec![
            format!("target.{target}.linker={clang:?}"),
            format!("target.{target}.rustflags=['-C', 'link-arg={PAGE_SIZE}']"),
        ],
        development_config: vec![DEBUG_INFO.into()],
        environment: vec![
            (format!("CC_{variable}"), clang),
            (format!("AR_{variable}"), tool(&compilers, "llvm-ar")),
            (sqlite::FLAGS_VARIABLE.into(), sqlite::flags().into()),
        ],
        link_arguments: vec![
            "-Wl,--pack-dyn-relocs=relr".into(),
            "-Wl,--icf=all".into(),
            "-Wl,--build-id=sha1".into(),
        ],
        ..Toolchain::default()
    })
}

pub(crate) fn development_toolchain(target: &'static str, project: &Project) -> Result<Toolchain> {
    let mut toolchain = toolchain(target)?;
    if project.dependencies.contains(sqlite::PACKAGE) {
        sqlite::show_to_the_app(&mut toolchain, target, linker(&Sdk::find()?, target)?)?;
    }
    Ok(toolchain)
}

pub(crate) fn build(project: &Project, to: Destination, profile: &str) -> Result<PathBuf> {
    let sdk = Sdk::find()?;
    let mut toolchain = toolchain(ARM)?;
    order::link_in_order(&mut toolchain, ARM, linker(&sdk, ARM)?)?;
    if to == Destination::AnotherApp {
        toolchain.features.push(FEATURE_OF_A_LIBRARY);
    }
    let library = toolchain.build_for_release(project, Output::Library, profile)?;
    package::check_entries(project, &library)?;
    let directory = library.parent().unwrap_or(Path::new("."));
    let (stripped, names) = split_symbols(project, &sdk, &library, directory)?;
    let contents = Contents {
        libraries: vec![stripped],
        abi: abi_of(ARM),
        is_debuggable: false,
    };
    match to {
        Destination::Devices => apk::pack(project, &sdk, &contents, directory),
        Destination::Store => bundle::pack(project, &sdk, &contents, &[names], directory),
        Destination::AnotherApp => aar::pack(project, &sdk, &contents, directory),
    }
}

pub(crate) fn fingerprint() -> Result<(String, bool)> {
    match Key::upload()? {
        Some(key) => Ok((key.fingerprint()?, true)),
        None => Ok((Key::debug()?.fingerprint()?, false)),
    }
}

fn split_symbols(
    project: &Project,
    sdk: &Sdk,
    library: &Path,
    directory: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let copier = tool(&sdk.compilers()?, "llvm-objcopy");
    let name = library.file_name().unwrap_or_default();
    let copy = |kept: &str, copy: &Path| -> Result<()> {
        fs::create_dir_all(copy.parent().unwrap_or(directory))?;
        let mut copying = Command::new(&copier);
        run(copying.arg(kept).args([library, copy])).map(drop)
    };
    let stripped = directory
        .join(format!("{}-apk/lib", project.package))
        .join(name);
    copy("--strip-all", &stripped)?;
    let mut names = symbols::directory_for(project, directory).join(name);
    names.as_mut_os_string().push(".dbg");
    copy("--only-keep-debug", &names)?;
    Ok((stripped, names))
}
