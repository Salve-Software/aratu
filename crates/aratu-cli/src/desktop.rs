//! Runs an app on this computer.

use std::env;
use std::net::SocketAddr;
use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result};

use crate::cargo::{Built, Toolchain};

const LIBRARY_PATH: &str = if cfg!(target_os = "macos") {
    "DYLD_FALLBACK_LIBRARY_PATH"
} else if cfg!(windows) {
    "PATH"
} else {
    "LD_LIBRARY_PATH"
};

pub(crate) fn launch(toolchain: &Toolchain, built: &Built, tool: SocketAddr) -> Result<Child> {
    let mut directories = vec![toolchain.standard_library_directory()?];
    let framework = built
        .framework
        .as_deref()
        .and_then(|library| library.parent());
    directories.extend(framework.map(ToOwned::to_owned));
    let before = env::var_os(LIBRARY_PATH).unwrap_or_default();
    directories.extend(env::split_paths(&before));
    Command::new(&built.file)
        .env(LIBRARY_PATH, env::join_paths(directories)?)
        .env(aratu_dev::ADDRESS_VARIABLE, tool.to_string())
        .stdin(Stdio::null())
        .spawn()
        .context("cannot open the app")
}
