//! What the systems of Apple have to link with.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::Result;

use super::System;
use crate::command::run;

const LIBRARIES: [&str; 8] = [
    "c++", "z", "sqlite3", "xml2", "resolv", "icucore", "bz2", "iconv",
];

pub(super) fn ask_xcrun(system: System, arguments: &[&str]) -> Result<String> {
    let mut xcrun = Command::new("xcrun");
    let told = run(xcrun.args(["--sdk", system.sdk()]).args(arguments))?;
    Ok(told.trim().to_owned())
}

// Most libraries say what they need of the system. For one that does not, the linker chooses from all.
pub(super) fn all_of_the_system(system: System) -> Result<Vec<String>> {
    let sysroot = ask_xcrun(system, &["--show-sdk-path"])?;
    let mut all = Vec::new();
    for entry in fs::read_dir(Path::new(&sysroot).join("System/Library/Frameworks"))? {
        let path = entry?.path();
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let list = fs::read_to_string(path.join(format!("{name}.tbd")));
        if list.is_ok_and(|list| is_for_all(&list)) {
            all.extend(["-framework".to_owned(), name.into_owned()]);
        }
    }
    all.extend(LIBRARIES.map(|library| format!("-l{library}")));
    Ok(all)
}

// After the first, the list has the libraries that this one shows as its own.
fn is_for_all(list: &str) -> bool {
    let own = list.split("\n--- ").next().unwrap_or(list);
    !own.contains("\nallowable-clients:")
}
