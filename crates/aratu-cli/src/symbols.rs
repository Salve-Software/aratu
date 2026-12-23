//! The symbols of a build, kept apart from the app.

use std::path::{Path, PathBuf};

use crate::project::Project;

const EXTENSION: &str = "symbols";

pub(crate) fn directory_for(project: &Project, results: &Path) -> PathBuf {
    results.join(format!("{}.{EXTENSION}", project.package))
}
