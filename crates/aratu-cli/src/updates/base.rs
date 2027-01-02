//! A build of an app in one file, for a later one to be compared with.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use aratu_patch::make::{Build, number_of};
use aratu_patch::{KIND, digits_of};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::kept::{self, Kept};
use super::{Kind, parts, settings_of, trial};
use crate::cache::files_in;
use crate::command::run;
use crate::output::{status, warn};
use crate::project::Project;
use crate::{Destination, Platform};

const EXTENSION: &str = "base";
const ABOUT: &str = "about.json";
const PROGRAM: &str = "program";
const ON_A_PHONE: &str = "on-a-phone.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct About {
    pub(super) version: String,
    pub(super) made_for: String,
    pub(super) is_for_store: bool,
    pub(super) profile: String,
    compiler: String,
    pub(super) framework: String,
    takes: String,
    pub(super) parts: BTreeMap<String, String>,
}

pub(super) struct Base {
    pub(super) about: About,
    pub(super) on_a_phone: Option<Vec<Value>>,
    linked: Kept,
}

pub(crate) fn keep_build(project: &Project, kind: Kind<'_>, result: &Path) -> Result<()> {
    let is_for_updates = settings_of(project)?.is_some();
    if !is_for_updates || kind.platform == Platform::Desktop && !cfg!(target_os = "macos") {
        return Ok(());
    }
    let mut base = Base::of_build(project, kind, result)?;
    base.on_a_phone = trial::run(project, &[])?.map(|trial| trial.kept);
    if base.on_a_phone.is_none() {
        let told = "do not pass, so no update will know what this build keeps on a phone";
        warn("The tests", told);
    }
    let file = base.file_beside_others(project, EXTENSION)?;
    fs::create_dir_all(folder_of(project))?;
    base.write(&file)?;
    let told = format!("{}, which `aratu patch` compares with", file.display());
    status("Kept", told);
    Ok(())
}

// One in a folder of this computer changes without another version.
fn framework_of(project: &Project) -> Result<String> {
    let version = &project.framework_version;
    if project.framework_sources.is_empty() {
        return Ok(version.clone());
    }
    let mut sum = Sha256::new();
    for folder in &project.framework_sources {
        for file in files_in(&folder.join("src"))? {
            sum.update(fs::read(&file)?);
        }
    }
    let digits = digits_of(&sum.finalize());
    Ok(format!("{version} ({})", &digits[..12]))
}

pub(super) fn folder_of(project: &Project) -> PathBuf {
    project.target_directory.join("updates")
}

impl Base {
    pub(super) fn of_build(project: &Project, kind: Kind<'_>, result: &Path) -> Result<Self> {
        let folder = kept::folder_for(project, kind.target(), kind.profile)?;
        Ok(Self {
            about: About {
                version: project.version.to_string(),
                made_for: kind.made_for().into(),
                is_for_store: kind.to == Destination::Store,
                profile: kind.profile.into(),
                compiler: compiler()?,
                framework: framework_of(project)?,
                takes: KIND.into(),
                parts: parts::parts_of(project, result)?,
            },
            on_a_phone: None,
            linked: Kept::read_from(&folder)?,
        })
    }

    pub(super) fn build(&self) -> Build<'_> {
        Build {
            objects: self.linked.objects.iter().map(Vec::as_slice).collect(),
            program: &self.linked.program,
        }
    }

    fn write(&self, file: &Path) -> Result<()> {
        let mut archive = ZipWriter::new(File::create(file)?);
        let options = SimpleFileOptions::default();
        archive.start_file(ABOUT, options)?;
        archive.write_all(&serde_json::to_vec_pretty(&self.about)?)?;
        if let Some(on_a_phone) = &self.on_a_phone {
            archive.start_file(ON_A_PHONE, options)?;
            archive.write_all(&serde_json::to_vec(on_a_phone)?)?;
        }
        archive.start_file(PROGRAM, options)?;
        archive.write_all(&self.linked.program)?;
        for (number, object) in self.linked.objects.iter().enumerate() {
            archive.start_file(format!("objects/{number:03}"), options)?;
            archive.write_all(object)?;
        }
        archive.finish()?;
        Ok(())
    }

    pub(super) fn read(file: &Path) -> Result<Self> {
        let opened = File::open(file).with_context(|| file.display().to_string())?;
        let archive = ZipArchive::new(opened);
        let mut archive = archive.with_context(|| format!("{} is no build", file.display()))?;
        let mut objects = BTreeMap::new();
        for index in 0..archive.len() {
            let mut part = archive.by_index(index)?;
            let mut content = Vec::new();
            part.read_to_end(&mut content)?;
            objects.insert(part.name()?.into_owned(), content);
        }
        let on_a_phone = objects.remove(ON_A_PHONE);
        let mut take = |name: &str| {
            let part = objects.remove(name);
            part.with_context(|| format!("{} has no {name}", file.display()))
        };
        Ok(Self {
            about: serde_json::from_slice(&take(ABOUT)?)?,
            on_a_phone: on_a_phone
                .map(|told| serde_json::from_slice(&told))
                .transpose()?,
            linked: Kept {
                program: take(PROGRAM)?,
                objects: objects.into_values().collect(),
            },
        })
    }

    pub(super) fn find(
        project: &Project,
        platform: Platform,
        chosen: Option<&Path>,
    ) -> Result<Self> {
        if let Some(file) = chosen {
            return Self::read(file);
        }
        let names: &[&str] = match platform {
            Platform::Android => &["android"],
            Platform::Ios => &["ios", "ios-simulator"],
            Platform::Desktop => &["macos"],
        };
        let start = format!("{}-", project.package);
        let is_one = |file: &PathBuf| {
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let is_of_app =
                name.starts_with(&start) && file.extension() == Some(EXTENSION.as_ref());
            is_of_app
                && names
                    .iter()
                    .any(|made_for| name.contains(&format!("-{made_for}-")))
        };
        let files = fs::read_dir(folder_of(project)).into_iter().flatten();
        let files = files.flatten().map(|entry| entry.path()).filter(is_one);
        let last = files.max_by_key(|file| {
            let known = fs::metadata(file).and_then(|known| known.modified());
            known.ok()
        });
        let Some(last) = last else {
            bail!(
                "no build of {} for {} to compare with. `aratu build` keeps one if the app takes updates, \
                 and --base chooses one from elsewhere",
                project.package,
                names[0]
            );
        };
        status("Comparing", format!("with {}", last.display()));
        Self::read(&last)
    }

    pub(super) fn check(&self, project: &Project) -> Result<()> {
        let version = project.version.to_string();
        ensure!(
            self.about.version == version,
            "this is for {} of the app, and `Cargo.toml` says {version}: an update keeps the version",
            self.about.version
        );
        ensure!(
            self.about.takes == KIND,
            "the app in the store has version {} of Aratu, which takes updates of another kind",
            self.about.framework
        );
        let compiler = compiler()?;
        ensure!(
            self.about.compiler == compiler,
            "the build was made with {}, and this is {compiler}, which makes everything anew. \
             `rustup override set` chooses the other one",
            self.about.compiler
        );
        Ok(())
    }

    pub(super) fn file_beside_others(&self, project: &Project, kind: &str) -> Result<PathBuf> {
        let About {
            version, made_for, ..
        } = &self.about;
        let digits = digits_of(&self.number()?);
        let name = format!("{}-{version}-{made_for}-{}", project.package, &digits[..12]);
        Ok(folder_of(project).join(name).with_added_extension(kind))
    }

    pub(super) fn number(&self) -> Result<Vec<u8>> {
        Ok(number_of(&self.linked.program)?)
    }

    pub(super) fn destination(&self) -> Destination {
        if self.about.is_for_store {
            Destination::Store
        } else {
            Destination::Devices
        }
    }
}

fn compiler() -> Result<String> {
    let told = run(Command::new("rustc").arg("--version"))?;
    Ok(told.trim().to_owned())
}
