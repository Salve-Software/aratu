//! What an `.aar` or a `.jar` of an SDK has, unpacked once.
//! <https://developer.android.com/studio/projects/android-library#aar-contents>

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::slice;

use anyhow::{Context, Result};
use zip::ZipArchive;

use crate::android::xml::Element;
use crate::cache::{files_in, remake_folder};

const FOR_WHO_BUILDS: [&str; 5] = [
    "annotations.zip",
    "lint",
    "META-INF/",
    "prefab/",
    "public.txt",
];

#[derive(Debug, Default)]
pub(crate) struct Parts {
    pub(crate) name: String,
    pub(crate) jars: Vec<PathBuf>,
    folder: PathBuf,
}

impl Parts {
    pub(super) fn of(name: String, file: &Path, folder: PathBuf) -> Result<Self> {
        let mut jars = vec![file.to_owned()];
        if file.extension().is_none_or(|extension| extension != "jar") {
            remake_folder(&folder, "", slice::from_ref(&jars[0]), || {
                unpack(file, &folder).with_context(|| file.display().to_string())
            })?;
            jars = jars_in(&folder)?;
        }
        Ok(Self { name, jars, folder })
    }

    fn part(&self, name: &str) -> Option<PathBuf> {
        let part = self.folder.join(name);
        part.exists().then_some(part)
    }

    pub(super) fn manifest(&self) -> Result<Option<Element>> {
        let Some(file) = self.part("AndroidManifest.xml") else {
            return Ok(None);
        };
        let manifest = Element::read(&fs::read_to_string(&file)?);
        manifest
            .map(Some)
            .with_context(|| file.display().to_string())
    }

    pub(crate) fn resources(&self) -> Option<PathBuf> {
        self.part("res")
    }

    pub(crate) fn assets(&self) -> Option<PathBuf> {
        self.part("assets")
    }

    pub(crate) fn libraries(&self, abi: &str) -> Option<PathBuf> {
        self.part(&format!("jni/{abi}"))
    }

    pub(crate) fn symbols(&self) -> Option<PathBuf> {
        self.part("R.txt")
    }

    // Those in a `.jar` are found by the shrinker, which also knows for which of its versions each one is.
    pub(crate) fn rules(&self) -> Option<PathBuf> {
        self.part("proguard.txt")
    }
}

fn jars_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut jars = vec![folder.join("classes.jar")];
    let more = folder.join("libs");
    if more.is_dir() {
        jars.extend(files_in(&more)?);
    }
    jars.retain(|jar| jar.exists() && jar.extension().is_some_and(|extension| extension == "jar"));
    Ok(jars)
}

fn unpack(file: &Path, folder: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(File::open(file)?)?;
    for index in 0..archive.len() {
        let mut part = archive.by_index(index)?;
        let place = part
            .enclosed_name()
            .context("a part of it would go elsewhere")?;
        let name = place.to_string_lossy();
        if part.is_dir() || FOR_WHO_BUILDS.iter().any(|start| name.starts_with(start)) {
            continue;
        }
        let place = folder.join(place);
        fs::create_dir_all(place.parent().unwrap_or(folder))?;
        io::copy(&mut part, &mut File::create(place)?)?;
    }
    Ok(())
}
