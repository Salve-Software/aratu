//! Builds the app for release.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::updates::{self, Kind};
use crate::{Destination, Platform, android, apple};

pub(crate) fn build(project: &Project, kind: Kind<'_>) -> Result<PathBuf> {
    let result = build_in(None, project, kind)?;
    updates::base::keep_build(project, kind, &result)?;
    Ok(result)
}

pub(crate) fn build_in(
    folder: Option<&Path>,
    project: &Project,
    kind: Kind<'_>,
) -> Result<PathBuf> {
    let Kind {
        platform,
        to,
        profile,
    } = kind;
    project.identifiers.check(platform)?;
    if platform == Platform::Desktop && to == Destination::AnotherApp {
        bail!("a library is for an app of a phone: `aratu build ios --library`, or `android`");
    }
    if to == Destination::AnotherApp && updates::settings_of(project)?.is_some() {
        bail!("the app around a library has its own updates: this one cannot take any by itself");
    }
    match platform {
        Platform::Android => android::build(project, to, profile, folder),
        Platform::Desktop if !cfg!(target_os = "macos") => {
            Toolchain::default().build_for_release(project, Output::Executable, profile)
        }
        Platform::Desktop | Platform::Ios => apple::build(project, kind, folder),
    }
}
