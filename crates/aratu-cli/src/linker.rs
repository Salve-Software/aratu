//! Cargo runs this program as the linker. It looks at what is linked, and then runs the real one.

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result};

use crate::cargo::Toolchain;
use crate::order::{self, ORDERED_BY};

const LINKER: &str = "ARATU_LINKER";

pub(crate) fn stand_before(toolchain: &mut Toolchain, target: &str, linker: PathBuf) -> Result<()> {
    let own = env::current_exe()?.display().to_string();
    let config = format!("target.{target}.linker={own:?}");
    toolchain.config.push(config);
    toolchain.environment.push((LINKER.into(), linker));
    Ok(())
}

pub(crate) fn asked_for() -> Option<OsString> {
    env::var_os(LINKER)
}

pub(crate) fn link(linker: &OsStr) -> Result<ExitCode> {
    let is_own = |argument: &OsString| argument.to_string_lossy().starts_with(ORDERED_BY);
    let (own, arguments): (Vec<_>, Vec<_>) = env::args_os().skip(1).partition(is_own);
    let output = output_of(&arguments);
    let mut linking = Command::new(linker);
    linking.args(&arguments);
    if let Some(library) = output.filter(|_| !own.is_empty()) {
        linking.args(order::arguments_for(&arguments, library)?);
    }
    let status = linking
        .status()
        .with_context(|| linker.display().to_string())?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn output_of(arguments: &[OsString]) -> Option<&Path> {
    let at = arguments.iter().position(|argument| argument == "-o")?;
    arguments.get(at + 1).map(Path::new)
}
