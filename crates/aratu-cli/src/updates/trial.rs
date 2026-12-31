//! Runs the tests of an app before phones get it. They also tell in which form the app keeps its values there.

use std::path::Path;
use std::process::Command;
use std::{fs, io};

use anyhow::{Context, Result};
use serde_json::Value;

use super::base::folder_of;
use crate::cache::files_in;
use crate::output::status;
use crate::project::Project;

const TO: &str = "ARATU_KEPT";
const BEFORE: &str = "ARATU_KEPT_BEFORE";

pub(super) struct Trial {
    pub(super) kept: Vec<Value>,
    pub(super) problems: Vec<String>,
}

// Without a trial the tests did not pass.
pub(super) fn run(project: &Project, kept_before: &[Value]) -> Result<Option<Trial>> {
    status("Testing", &project.package);
    let folder = folder_of(project).join("kept");
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    let (now, before) = (folder.join("now"), folder.join("before"));
    for part in [&now, &before] {
        fs::create_dir_all(part)?;
    }
    for (number, told) in kept_before.iter().enumerate() {
        fs::write(
            before.join(format!("{number}.json")),
            serde_json::to_vec(told)?,
        )?;
    }
    let mut cargo = tests_of(&project.package);
    cargo.env(TO, &now).env(BEFORE, &before);
    let done = cargo.status().context("cannot run `cargo test`")?;
    let trial = done.success().then(|| read(&now));
    trial.transpose()
}

// All that a build prints is the path of its result.
fn tests_of(package: &str) -> Command {
    let mut cargo = Command::new("cargo");
    cargo.args(["test", "--package", package]);
    cargo.stdout(io::stderr());
    cargo
}

fn read(folder: &Path) -> Result<Trial> {
    let read = |file: &_| Ok(serde_json::from_slice(&fs::read(file)?)?);
    let kept: Vec<Value> = files_in(folder)?.iter().map(read).collect::<Result<_>>()?;
    let problems = kept.iter().filter_map(|told| told["problems"].as_array());
    let problems = problems.flatten().filter_map(Value::as_str);
    let mut problems: Vec<String> = problems.map(ToOwned::to_owned).collect();
    problems.sort();
    problems.dedup();
    Ok(Trial { kept, problems })
}
