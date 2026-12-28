//! The copy of SQLite inside of an app: smaller, without what apps do not use, and in sight of the app
//! while it is developed.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use anyhow::{Context, Result};

use crate::cargo::Toolchain;

pub(crate) const PACKAGE: &str = "libsqlite3-sys";
pub(crate) const FLAGS_VARIABLE: &str = "LIBSQLITE3_FLAGS";

const LINKER: &str = "ARATU_LINKER_WITH_SQLITE";
const VERSION_SCRIPT: &str = "-Wl,--version-script=";
const ALL_IN_SIGHT: &str = "global:\n";
const FUNCTIONS: &str = "    sqlite3_*;\n";
const FLAGS: [&str; 13] = [
    "-USQLITE_ENABLE_API_ARMOR",
    "-USQLITE_ENABLE_COLUMN_METADATA",
    "-USQLITE_ENABLE_DBSTAT_VTAB",
    "-USQLITE_ENABLE_FTS3",
    "-USQLITE_ENABLE_FTS3_PARENTHESIS",
    "-USQLITE_ENABLE_LOAD_EXTENSION",
    "-USQLITE_ENABLE_RTREE",
    "-USQLITE_ENABLE_STAT4",
    "-USQLITE_SOUNDEX",
    "-DSQLITE_DEFAULT_MEMSTATUS=0",
    "-DSQLITE_OMIT_DEPRECATED",
    "-DSQLITE_OMIT_LOAD_EXTENSION",
    "-DSQLITE_OMIT_SHARED_CACHE",
];

pub(crate) fn flags() -> String {
    FLAGS.join(" ")
}

// In development it is in the library of the framework, which hides all that is not of Rust. The compiler
// puts small functions of `rusqlite` in the app, and those call it. So cargo runs this program as the
// linker, which opens the list of what is in sight and then runs the real one.
pub(crate) fn show_to_the_app(
    toolchain: &mut Toolchain,
    target: &str,
    linker: PathBuf,
) -> Result<()> {
    let own = env::current_exe()?.display().to_string();
    let config = format!("target.{target}.linker={own:?}");
    toolchain.development_config.push(config);
    toolchain.environment.push((LINKER.into(), linker));
    Ok(())
}

pub(crate) fn linker() -> Option<OsString> {
    env::var_os(LINKER)
}

fn with_functions(script: &str) -> String {
    script.replacen(ALL_IN_SIGHT, &format!("{ALL_IN_SIGHT}{FUNCTIONS}"), 1)
}

pub(crate) fn link(linker: &OsStr) -> Result<ExitCode> {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let texts = arguments.iter().filter_map(|argument| argument.to_str());
    for script in texts.filter_map(|argument| argument.strip_prefix(VERSION_SCRIPT)) {
        fs::write(script, with_functions(&fs::read_to_string(script)?))?;
    }
    let status = Command::new(linker).args(&arguments).status();
    let status = status.with_context(|| linker.display().to_string())?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_of_sqlite_are_in_sight_beside_those_of_rust() {
        let script = "{\n  global:\n    _ZN5aratu;\n\n  local:\n    *;\n};\n";
        let shown = "{\n  global:\n    sqlite3_*;\n    _ZN5aratu;\n\n  local:\n    *;\n};\n";
        assert_eq!(with_functions(script), shown);
        assert_eq!(with_functions("{ local: *; };"), "{ local: *; };");
    }
}
