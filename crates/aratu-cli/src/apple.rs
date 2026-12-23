//! iOS and macOS: the toolchain of cargo and the app bundles.

mod bundle;
mod entitlements;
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

fn simulator_toolchain(project: &Project) -> Result<Toolchain> {
    Ok(Toolchain {
        target: Some(SIMULATOR),
        link_arguments: entitlements::link_arguments(project)?,
        ..Toolchain::default()
    })
}

pub(crate) fn development_toolchain(project: &Project) -> Result<Toolchain> {
    let mut toolchain = simulator_toolchain(project)?;
    let directory = toolchain.standard_library_directory()?;
    let search_path = format!("-Wl,-rpath,{}", directory.display());
    toolchain.link_arguments.push(search_path);
    Ok(toolchain)
}

pub(crate) fn build(project: &Project, platform: Platform, profile: &str) -> Result<PathBuf> {
    let toolchain = match platform {
        Platform::Ios => simulator_toolchain(project)?,
        _ => Toolchain::default(),
    };
    let executable = toolchain.build_for_release(project, Output::Executable, profile)?;
    let directory = executable.parent().unwrap_or(Path::new("."));
    bundle::create(project, &executable, platform, directory)
}
