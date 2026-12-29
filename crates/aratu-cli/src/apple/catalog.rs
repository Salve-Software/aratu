//! Catalogs of images and colors, compiled by the tool of the system.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use plist::Dictionary;

use super::System;
use crate::command::run;

pub(super) fn compile(
    catalogs: &[PathBuf],
    system: System,
    oldest: &str,
    more: &[&str],
    work: &Path,
    to: &Path,
) -> Result<Dictionary> {
    let information = work.join("info.plist");
    let mut compile = Command::new("xcrun");
    compile.arg("actool").args(catalogs).args(more);
    compile.args(["--platform", system.sdk()]);
    compile.args(["--target-device", "iphone", "--target-device", "ipad"]);
    compile.args(["--minimum-deployment-target", oldest, "--compile"]);
    compile.arg(to).arg("--output-partial-info-plist");
    run(compile.arg(&information))?;
    Ok(plist::from_file(information)?)
}
