//! The resources of an APK: the icon, the launch screen, the languages, and the directories of the crates.

use std::fs;
use std::path::{Path, PathBuf};
use std::slice;

use anyhow::Result;

use super::sdk::Sdk;
use super::sdks::Sdks;
use super::sdks::archive::Parts;
use super::{firebase, languages, launch, passwords, widgets};
use crate::cache::{files_in, remake, remake_folder};
use crate::command::run;
use crate::icon::Icon;
use crate::project::Project;

const ADAPTIVE_ICON: &str = include_str!("../../templates/adaptive-icon.xml");
const LOCAL_SERVERS: &str = include_str!("../../templates/local-servers.xml");
// 108 points at the highest density.
const ICON_SIDE: u32 = 432;

// The last ones have priority.
pub(super) fn compile(project: &Project, sdk: &Sdk, parts: &Path) -> Result<Vec<PathBuf>> {
    let mut compiled = Vec::new();
    if let Some(source) = &project.icon {
        let directory = parts.join("icon");
        let record = parts.join("icon-source.txt");
        let inputs = slice::from_ref(source);
        remake(&record, inputs, || draw_icon(source, &directory))?;
        compiled.push(compile_directory(&directory, "icon", sdk, parts)?);
    }
    let directory = parts.join("launch");
    launch::write(project, &directory)?;
    compiled.push(compile_directory(&directory, "launch", sdk, parts)?);
    let directory = parts.join("network");
    remake_folder(&directory, "", &[], || write_local_servers(&directory))?;
    compiled.push(compile_directory(&directory, "servers", sdk, parts)?);
    if let Some(file) = &project.android_sdks.google_services {
        let (directory, identifier) = (parts.join("firebase"), &project.identifiers.android);
        remake_folder(&directory, identifier, slice::from_ref(file), || {
            firebase::write(file, identifier, &directory)
        })?;
        compiled.push(compile_directory(&directory, "firebase", sdk, parts)?);
    }
    compiled.extend(compile_those_of_crates(project, sdk, parts)?);
    let directory = parts.join("passwords");
    if passwords::write(project, &directory)? {
        compiled.push(compile_directory(&directory, "sites", sdk, parts)?);
    }
    let directory = parts.join("languages");
    if languages::write(project, &directory)? {
        compiled.push(compile_directory(&directory, "names", sdk, parts)?);
    }
    Ok(compiled)
}

pub(super) fn folders_of_code(project: &Project, parts: &Path) -> Result<Vec<PathBuf>> {
    let mut folders = project.resources.clone();
    let of_widgets = parts.join("widgets");
    if widgets::write_resources(project, &of_widgets)? {
        folders.push(of_widgets);
    }
    Ok(folders)
}

pub(super) fn compile_those_of_crates(
    project: &Project,
    sdk: &Sdk,
    parts: &Path,
) -> Result<Vec<PathBuf>> {
    let compile = |(number, directory): (usize, PathBuf)| {
        compile_directory(&directory, &format!("resources-{number}"), sdk, parts)
    };
    let folders = folders_of_code(project, parts)?.into_iter();
    folders.enumerate().map(compile).collect()
}

pub(super) fn compile_those_of_sdks(sdks: &Sdks, sdk: &Sdk, parts: &Path) -> Result<Vec<PathBuf>> {
    let folders = sdks.last_first().filter_map(Parts::resources);
    let compile = |folder: PathBuf| {
        let of_sdk = folder.parent().and_then(Path::file_name);
        let name = of_sdk.unwrap_or_default().to_string_lossy();
        compile_directory(&folder, &format!("sdks/{name}"), sdk, parts)
    };
    folders.map(compile).collect()
}

fn write_local_servers(directory: &Path) -> Result<()> {
    let directory = directory.join("xml");
    fs::create_dir_all(&directory)?;
    Ok(fs::write(
        directory.join("aratu_network.xml"),
        LOCAL_SERVERS,
    )?)
}

fn draw_icon(source: &Path, directory: &Path) -> Result<()> {
    let (adaptive, art) = (
        directory.join("mipmap-anydpi-v26"),
        directory.join("mipmap-xxxhdpi"),
    );
    fs::create_dir_all(&adaptive)?;
    fs::create_dir_all(&art)?;
    fs::write(adaptive.join("icon.xml"), ADAPTIVE_ICON)?;
    fs::write(
        art.join("icon_art.png"),
        Icon::read(source)?.for_android(ICON_SIDE)?,
    )?;
    Ok(())
}

fn compile_directory(directory: &Path, name: &str, sdk: &Sdk, parts: &Path) -> Result<PathBuf> {
    let archive = parts.join(format!("{name}.zip"));
    let record = parts.join(format!("{name}-resources.txt"));
    remake(&record, &files_in(directory)?, || {
        let mut compile = sdk.build_tool("aapt2")?;
        compile.args(["compile", "--dir"]).arg(directory);
        run(compile.arg("-o").arg(&archive)).map(drop)
    })?;
    Ok(archive)
}
