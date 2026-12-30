//! The static libraries of an SDK as one framework. In the executable of the app they would bring all
//! that they need into its start.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::xcframework::Slice;
use super::{Sdks, copy};
use crate::apple::libraries::{all_of_the_system, ask_xcrun};
use crate::apple::{OLDEST_IOS, System, privacy};
use crate::command::run;

pub(super) fn make(sdks: &Sdks, name: &str, parts: &[&Slice], framework: &Path) -> Result<()> {
    let (system, binary) = (sdks.system, framework.join(name));
    let mut arguments = sdks.for_the_linker_to_choose();
    if link(system, name, parts, &arguments, &binary).is_err() {
        arguments.extend(all_of_the_system(system)?);
        link(system, name, parts, &arguments, &binary)
            .context("the parts of an SDK go in one folder, which `frameworks` names")?;
    }
    let mut told = Dictionary::new();
    for part in parts.iter().filter(|part| part.library.is_dir()) {
        let own = [&part.name, "Info.plist", privacy::FILE].map(|file| part.library.join(file));
        let mut files = part.files_for_the_app()?;
        files.retain(|file| !own.contains(file));
        copy(&files, &part.library, framework)?;
        if own[2].exists() {
            privacy::add_file(&mut told, &own[2])?;
        }
    }
    if !told.is_empty() {
        Value::Dictionary(told).to_file_xml(framework.join(privacy::FILE))?;
    }
    let information = Value::Dictionary(sdks.information(name));
    Ok(information.to_file_xml(framework.join("Info.plist"))?)
}

fn link(
    system: System,
    name: &str,
    parts: &[&Slice],
    more: &[String],
    binary: &Path,
) -> Result<()> {
    let sysroot = ask_xcrun(system, &["--show-sdk-path"])?;
    let compiler = PathBuf::from(ask_xcrun(system, &["--find", "swiftc"])?);
    let tools = compiler.ancestors().nth(2).context("a folder of tools")?;
    let mut link = Command::new("xcrun");
    link.args(["--sdk", system.sdk(), "clang", "-dynamiclib", "-w"]);
    link.args(["-target", &system.target_of_clang(OLDEST_IOS)]);
    for part in parts {
        link.args(["-Xlinker", "-force_load", "-Xlinker"]);
        link.arg(&part.binary);
    }
    for argument in more {
        link.args(["-Xlinker", argument]);
    }
    link.args(["-Wl,-dead_strip", "-Wl,-x", "-Wl,-rpath,/usr/lib/swift"]);
    link.arg(format!("-L{}/lib/swift/{}", tools.display(), system.sdk()));
    link.arg(format!("-L{sysroot}/usr/lib/swift"));
    link.arg(format!("-Wl,-install_name,@rpath/{name}.framework/{name}"));
    run(link.arg("-o").arg(binary)).map(drop)
}
