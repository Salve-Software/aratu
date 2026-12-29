//! Builds the app for release.

use std::path::PathBuf;

use anyhow::{Result, bail};

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::{Destination, Platform, android, apple};

pub(crate) fn build(
    project: &Project,
    platform: Platform,
    to: Destination,
    profile: &str,
) -> Result<PathBuf> {
    project.identifiers.check(platform)?;
    if platform == Platform::Desktop && to == Destination::AnotherApp {
        bail!("a library is for an app of a phone: `aratu build ios --library`, or `android`");
    }
    match platform {
        Platform::Android => android::build(project, to, profile),
        Platform::Desktop if !cfg!(target_os = "macos") => {
            Toolchain::default().build_for_release(project, Output::Executable, profile)
        }
        Platform::Desktop | Platform::Ios => apple::build(project, platform, to, profile),
    }
}
