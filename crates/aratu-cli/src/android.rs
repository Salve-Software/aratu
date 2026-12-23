//! Android: the toolchain of cargo and the APK.

mod apk;
pub(crate) mod device;
mod manifest;
mod resources;
pub(crate) mod sdk;

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::sqlite;

use apk::Contents;
use sdk::{Sdk, tool};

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

pub(crate) fn toolchain(target: &'static str) -> Result<Toolchain> {
    let compilers = Sdk::find()?.compilers()?;
    let clang = tool(&compilers, &format!("{target}{MIN_SDK}-clang"));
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
        link_arguments: vec!["-Wl,--pack-dyn-relocs=relr".into(), "-Wl,--icf=all".into()],
    })
}

pub(crate) fn build(project: &Project, profile: &str) -> Result<PathBuf> {
    let library = toolchain(ARM)?.build_for_release(project, Output::Library, profile)?;
    let directory = library.parent().unwrap_or(Path::new("."));
    let contents = Contents {
        libraries: vec![library.clone()],
        abi: abi_of(ARM),
        is_debuggable: false,
    };
    apk::pack(project, &Sdk::find()?, &contents, directory)
}
