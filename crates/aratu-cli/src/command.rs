//! Runs the programs of the platforms.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::process::{Command, Output};

use anyhow::{Context, Result, anyhow, bail};

pub(crate) fn run(command: &mut Command) -> Result<String> {
    let program = command.get_program().to_owned();
    let output = command
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => anyhow!("`{}` was not found", name_of(&program)),
            _ => error.into(),
        })
        .with_context(|| format!("cannot run `{}`", name_of(&program)))?;
    let Output {
        status,
        stdout,
        stderr,
    } = output;
    let stdout = String::from_utf8_lossy(&stdout).into_owned();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr);
        let reason = [stderr.trim(), stdout.trim()].join("\n");
        bail!("`{}` failed: {}", name_of(&program), reason.trim());
    }
    Ok(stdout)
}

fn name_of(program: &OsStr) -> String {
    let path = std::path::Path::new(program);
    let name = path.file_name().unwrap_or(program);
    name.to_string_lossy().into_owned()
}
