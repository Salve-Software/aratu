//! Builds the app for release.

use std::path::PathBuf;

use anyhow::{Result, bail};

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::{Destination, Platform, android, apple};

pub(crate) fn build_framework(
    project: &Project,
    platform: Platform,
    profile: &str,
) -> Result<PathBuf> {
    if platform != Platform::Ios {
        bail!(
            "a framework is for iOS: `aratu build ios --framework`. On Android another app has the \
             library that `aratu build android` makes, and `aratu docs existing-app` says how"
        );
    }
    project.identifiers.check(platform)?;
    apple::framework::build(project, profile)
}

pub(crate) fn build(
    project: &Project,
    platform: Platform,
    to: Destination,
    profile: &str,
) -> Result<PathBuf> {
    project.identifiers.check(platform)?;
    match platform {
        Platform::Android => android::build(project, to, profile),
        Platform::Desktop if !cfg!(target_os = "macos") => {
            Toolchain::default().build_for_release(project, Output::Executable, profile)
        }
        Platform::Desktop | Platform::Ios => apple::build(project, platform, to, profile),
    }
}
