//! A framework from the Swift or the Objective-C of the app itself, for what no Rust can call: an SDK that
//! is only for Swift, or a widget that has to be drawn again.

use std::path::{Path, PathBuf};

use anyhow::Result;
use plist::Value;

use super::Sdks;
use crate::apple::OLDEST_IOS;
use crate::apple::code::{Code, Kind};

pub(super) fn make(
    sdks: &Sdks,
    name: &str,
    folder: &Path,
    files: &[PathBuf],
    framework: &Path,
) -> Result<()> {
    let code = Code {
        system: sdks.system,
        kind: Kind::Framework,
        name,
        oldest: OLDEST_IOS,
    };
    let objects = code.compile(files, &sdks.search_paths(), &sdks.folder)?;
    let mut arguments = sdks.for_the_linker_to_choose();
    let place = format!("@rpath/{name}.framework/{name}");
    arguments.extend(["-install_name".to_owned(), place]);
    code.link(&objects, &arguments, &framework.join(name))?;
    let mut information = sdks.information(name);
    information.extend(code.add_resources(files, folder, &sdks.folder, framework)?);
    let information = Value::Dictionary(information);
    Ok(information.to_file_xml(framework.join("Info.plist"))?)
}
