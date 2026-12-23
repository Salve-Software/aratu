//! iOS and macOS: the toolchain of cargo and the app bundles.

mod bundle;
mod icon;
pub(crate) mod simulator;

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::Platform;
use crate::cargo::{Output, Toolchain};
use crate::project::Project;

pub(crate) const SIMULATOR: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-apple-ios-sim"
} else {
    "x86_64-apple-ios"
};

pub(crate) fn simulator_toolchain() -> Result<Toolchain> {
    let mut toolchain = Toolchain {
        target: Some(SIMULATOR),
        ..Toolchain::default()
    };
    let directory = toolchain.standard_library_directory()?;
    let search_path = format!("-Wl,-rpath,{}", directory.display());
    toolchain.link_arguments.push(search_path);
    Ok(toolchain)
}

pub(crate) fn build(project: &Project, platform: Platform, profile: &str) -> Result<PathBuf> {
    let target = (platform == Platform::Ios).then_some(SIMULATOR);
    let toolchain = Toolchain {
        target,
        ..Toolchain::default()
    };
    let executable = toolchain.build_for_release(project, Output::Executable, profile)?;
    let directory = executable.parent().unwrap_or(Path::new("."));
    bundle::create(project, &executable, platform, directory)
}
