//! What a linker got and what it made of that, kept for the next build to be compared with.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use object::read::archive::ArchiveFile;
use object::{File, Object, ObjectSection};

use crate::cache::files_in;
use crate::project::Project;

pub(crate) const KEPT_IN: &str = "--kept-in=";
const PROGRAM: &str = "program";
const OBJECTS: &str = "objects";

pub(crate) struct Kept {
    pub(crate) objects: Vec<Vec<u8>>,
    pub(crate) program: Vec<u8>,
}

// Cargo does not link again for a folder that somebody removed, but it does for one with another name.
pub(super) fn folder_for(project: &Project, target: &str, profile: &str) -> Result<PathBuf> {
    let around = project.target_directory.join("aratu-linked");
    let around = around.join(target).join(profile).join(&project.package);
    let known = fs::read_dir(&around).into_iter().flatten().flatten();
    let mut known = known.map(|entry| entry.path());
    if let Some(folder) = known.find(|folder| folder.join(PROGRAM).is_file()) {
        return Ok(folder);
    }
    Ok(around.join(UNIX_EPOCH.elapsed()?.as_millis().to_string()))
}

pub(crate) fn keep(arguments: &[OsString], output: &Path, folder: &Path) -> Result<()> {
    let objects = folder.join(OBJECTS);
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    fs::create_dir_all(&objects)?;
    let is_object = |file: &&Path| {
        let kinds = ["o", "a", "rlib"].map(OsStr::new);
        file.extension().is_some_and(|kind| kinds.contains(&kind))
    };
    let files = arguments.iter().map(Path::new).filter(is_object);
    for (number, file) in files.enumerate() {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let bytes = read(file)?;
        fs::write(objects.join(format!("{number:03}-{name}")), bytes)?;
    }
    fs::write(folder.join(PROGRAM), read(output)?)?;
    Ok(())
}

impl Kept {
    pub(super) fn read_from(folder: &Path) -> Result<Self> {
        let objects = files_in(&folder.join(OBJECTS))?;
        let objects = objects.iter().map(|file| Ok(fs::read(file)?));
        Ok(Self {
            objects: objects.collect::<Result<_>>()?,
            program: fs::read(folder.join(PROGRAM)).context("the app was not linked anew")?,
        })
    }
}

fn read(file: &Path) -> Result<Vec<u8>> {
    let mut bytes = fs::read(file).with_context(|| file.display().to_string())?;
    for (start, size) in parts_without_use(&bytes) {
        let (start, size) = (start as usize, size as usize);
        bytes[start..start + size].fill(0);
    }
    Ok(bytes)
}

// What is for a debugger is most of a file, and has nothing to do with what the app does.
fn parts_without_use(bytes: &[u8]) -> Vec<(u64, u64)> {
    let Ok(archive) = ArchiveFile::parse(bytes) else {
        return for_debuggers(bytes);
    };
    let members = archive.members().flatten();
    let parts = members.flat_map(|member| {
        let (start, size) = member.file_range();
        let content = member.data(bytes).unwrap_or_default();
        let parts = if File::parse(content).is_ok() {
            for_debuggers(content)
        } else {
            vec![(0, size)]
        };
        parts.into_iter().map(move |(at, size)| (start + at, size))
    });
    parts.collect()
}

fn for_debuggers(bytes: &[u8]) -> Vec<(u64, u64)> {
    let Ok(file) = File::parse(bytes) else {
        return Vec::new();
    };
    let is_for_them = |section: &object::Section<'_, '_>| {
        let is_dwarf = matches!(section.segment_name(), Ok(Some("__DWARF")));
        is_dwarf || section.name().is_ok_and(|name| name.contains(".debug_"))
    };
    let sections = file.sections().filter(is_for_them);
    sections
        .filter_map(|section| section.file_range())
        .collect()
}
