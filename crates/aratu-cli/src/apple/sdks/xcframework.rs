//! An `.xcframework` has the same library for several systems, of which an app takes one.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use object::macho::{FAT_MAGIC, MH_DYLIB, MH_MAGIC_64};
use serde::Deserialize;

use super::copy;
use crate::apple::System;
use crate::cache::files_in;
use crate::command::run;

const EXTENSION: &str = "xcframework";
const LEFT_OUT: [&str; 4] = ["Headers", "PrivateHeaders", "Modules", "_CodeSignature"];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Contents {
    available_libraries: Vec<Library>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Library {
    library_identifier: String,
    library_path: PathBuf,
    supported_architectures: Vec<String>,
    supported_platform: String,
    supported_platform_variant: Option<String>,
}

impl Library {
    fn is_for(&self, system: System) -> bool {
        let variant = match system {
            System::Simulator => Some("simulator"),
            System::Phone | System::Mac => None,
        };
        let architectures = &mut self.supported_architectures.iter();
        self.supported_platform == "ios"
            && self.supported_platform_variant.as_deref() == variant
            && architectures.any(|known| known == system.architecture())
    }
}

pub(super) struct Slice {
    pub(super) published: PathBuf,
    pub(super) name: String,
    pub(super) library: PathBuf,
    pub(super) binary: PathBuf,
    pub(super) is_dynamic: bool,
}

pub(super) fn slices_in(entry: &Path, system: System) -> Result<Vec<Slice>> {
    let mut found = BTreeMap::new();
    find(entry, &mut found)?;
    found.values().map(|path| Slice::of(path, system)).collect()
}

// An SDK of several parts may have the same one in more than one of its folders.
fn find(path: &Path, found: &mut BTreeMap<std::ffi::OsString, PathBuf>) -> Result<()> {
    if path.extension().is_some_and(|known| known == EXTENSION) {
        let name = path.file_name().unwrap_or_default().to_owned();
        found.entry(name).or_insert_with(|| path.to_owned());
        return Ok(());
    }
    for entry in fs::read_dir(path)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, found)?;
        }
    }
    Ok(())
}

impl Slice {
    fn of(xcframework: &Path, system: System) -> Result<Self> {
        let whole = || xcframework.display().to_string();
        let contents: Contents =
            plist::from_file(xcframework.join("Info.plist")).with_context(whole)?;
        let mut libraries = contents.available_libraries.into_iter();
        let library = libraries.find(|library| library.is_for(system));
        let library = library.with_context(|| {
            format!(
                "{} has nothing for the {} of {}",
                whole(),
                system.architecture(),
                system.sdk()
            )
        })?;
        let place = xcframework.join(library.library_identifier);
        let library = place.join(library.library_path);
        let name = library.file_stem().unwrap_or_default().to_string_lossy();
        let is_framework = library
            .extension()
            .is_some_and(|known| known == "framework");
        let binary = if is_framework {
            library.join(&*name)
        } else {
            library.clone()
        };
        let is_dynamic = is_dynamic(&binary).with_context(|| binary.display().to_string())?;
        if is_dynamic && !is_framework {
            bail!(
                "{} is a library with no framework around it, which iOS refuses",
                whole()
            );
        }
        Ok(Self {
            published: xcframework.to_owned(),
            name: name
                .strip_prefix("lib")
                .filter(|_| !is_framework)
                .unwrap_or(&name)
                .into(),
            is_dynamic,
            library,
            binary,
        })
    }

    pub(super) fn files(&self) -> Result<Vec<PathBuf>> {
        if self.library.is_dir() {
            files_in(&self.library)
        } else {
            Ok(vec![self.library.clone()])
        }
    }

    pub(super) fn files_for_the_app(&self) -> Result<Vec<PathBuf>> {
        let left_out = LEFT_OUT.map(|folder| self.library.join(folder));
        let mut files = self.files()?;
        files.retain(|file| !left_out.iter().any(|folder| file.starts_with(folder)));
        Ok(files)
    }

    pub(super) fn copy_to(&self, framework: &Path, system: System) -> Result<()> {
        copy(&self.files_for_the_app()?, &self.library, framework)?;
        let binary = framework.join(&self.name);
        if first_word(&binary)? == FAT_MAGIC.to_be_bytes() {
            let mut thin = Command::new("xcrun");
            thin.arg("lipo").arg(&binary);
            thin.args(["-thin", system.architecture(), "-output"]);
            run(thin.arg(&binary))?;
        }
        Ok(())
    }
}

fn first_word(file: &Path) -> Result<[u8; 4]> {
    let mut word = [0; 4];
    File::open(file)?.read_exact(&mut word)?;
    Ok(word)
}

// All the architectures of a file are of the same kind, so the first of them tells it.
fn is_dynamic(binary: &Path) -> Result<bool> {
    let mut file = File::open(binary)?;
    let mut word_at = |place: u32| -> Result<[u8; 4]> {
        let mut word = [0; 4];
        file.seek(SeekFrom::Start(place.into()))?;
        file.read_exact(&mut word)?;
        Ok(word)
    };
    let start = if word_at(0)? == FAT_MAGIC.to_be_bytes() {
        u32::from_be_bytes(word_at(16)?)
    } else {
        0
    };
    Ok(word_at(start)? == MH_MAGIC_64.to_le_bytes()
        && word_at(start + 12)? == MH_DYLIB.0.to_le_bytes())
}
