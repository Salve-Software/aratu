//! The frameworks in an app that are not in Rust. The app does not say to the system that it needs them,
//! so they cost nothing as it opens, and are loaded when it asks for one.

mod merged;
#[cfg(test)]
pub(crate) mod tests;
mod xcframework;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use plist::Dictionary;

use super::{System, bundle, signing};
use crate::cache::{files_in, remake_folder};
use crate::project::Project;
use xcframework::Slice;

const FOLDER: &str = "Frameworks";

type Entry<'a> = (&'a Path, Vec<Slice>);

pub(super) struct Sdks<'a> {
    project: &'a Project,
    system: System,
    folder: PathBuf,
    names: BTreeSet<String>,
}

impl<'a> Sdks<'a> {
    pub(super) fn prepare(project: &'a Project, system: System) -> Result<Self> {
        let work = project.target_directory.join("frameworks");
        let mut sdks = Self {
            project,
            system,
            folder: work.join(&project.package).join(system.sdk()).join(FOLDER),
            names: BTreeSet::new(),
        };
        let entries = project.embedded.frameworks.iter();
        let entries = entries.map(|entry| Ok((entry.as_path(), slices_in(entry, system)?)));
        let entries: Vec<Entry> = entries.collect::<Result<_>>()?;
        sdks.copy_dynamic(&entries)?;
        sdks.merge_static(&entries)?;
        Ok(sdks)
    }

    fn copy_dynamic(&mut self, entries: &[Entry]) -> Result<()> {
        for slice in entries.iter().flat_map(|(_, slices)| slices) {
            if slice.is_dynamic {
                self.make(&slice.name, &slice.files()?, |sdks, made| {
                    slice.copy_to(made, sdks.system)
                })?;
            }
        }
        Ok(())
    }

    fn merge_static(&mut self, entries: &[Entry]) -> Result<()> {
        for (entry, slices) in entries {
            let parts: Vec<&Slice> = slices.iter().filter(|slice| !slice.is_dynamic).collect();
            if parts.is_empty() {
                continue;
            }
            let (name, inputs) = (name_of(entry), parts.iter().map(|part| part.files()));
            let inputs = inputs.collect::<Result<Vec<_>>>()?.concat();
            self.make(&name, &inputs, |sdks, made| {
                merged::make(sdks, &name, &parts, made)
            })?;
        }
        Ok(())
    }

    fn all(&self) -> impl Iterator<Item = PathBuf> {
        let name = |name| self.folder.join(format!("{name}.framework"));
        self.names.iter().map(name)
    }

    fn make(
        &mut self,
        name: &str,
        inputs: &[PathBuf],
        make: impl FnOnce(&Self, &Path) -> Result<()>,
    ) -> Result<()> {
        if self.names.contains(name) {
            bail!("two `frameworks` of [package.metadata.aratu.ios] are named {name}");
        }
        let made = self.folder.join(format!("{name}.framework"));
        remake_folder(&made, &self.project.stamp(), inputs, || {
            make(self, &made)?;
            match self.system {
                System::Simulator => signing::sign_by_name(&made),
                System::Phone | System::Mac => Ok(()),
            }
        })
        .with_context(|| format!("the framework {name}"))?;
        self.names.insert(name.to_owned());
        Ok(())
    }

    pub(super) fn link_arguments(&self) -> Vec<String> {
        if self.names.is_empty() {
            return Vec::new();
        }
        vec![
            format!("-F{}", self.folder.display()),
            format!("-Wl,-rpath,@executable_path/{FOLDER}"),
        ]
    }

    fn for_the_linker_to_choose(&self) -> Vec<String> {
        let mut choices = vec!["-dead_strip_dylibs".to_owned()];
        choices.push(format!("-F{}", self.folder.display()));
        for name in &self.names {
            choices.extend(["-framework".to_owned(), name.clone()]);
        }
        choices
    }

    fn information(&self, name: &str) -> Dictionary {
        let is_allowed = |letter: char| letter.is_ascii_alphanumeric();
        let own = name.replace(|letter| !is_allowed(letter), "-");
        let identifier = format!("{}.{own}", self.project.identifiers.apple);
        bundle::information_of_a_framework(self.project, self.system, name, &identifier)
    }

    pub(super) fn add_to(&self, app: &Path) -> Result<()> {
        for framework in self.all() {
            let place = app.join(FOLDER).join(framework.strip_prefix(&self.folder)?);
            copy(&files_in(&framework)?, &framework, &place)?;
        }
        Ok(())
    }
}

fn name_of(entry: &Path) -> String {
    let name = entry.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn slices_in(entry: &Path, system: System) -> Result<Vec<Slice>> {
    let text = || {
        let entry = entry.display();
        format!("{entry} is in `frameworks` of [package.metadata.aratu.ios]")
    };
    let slices = xcframework::slices_in(entry, system).with_context(text)?;
    if slices.is_empty() {
        bail!("{}, and has no `.xcframework`", text());
    }
    Ok(slices)
}

fn copy(files: &[PathBuf], from: &Path, to: &Path) -> Result<()> {
    for file in files {
        let place = to.join(file.strip_prefix(from)?);
        fs::create_dir_all(place.parent().unwrap_or(to))?;
        fs::copy(file, &place).with_context(|| file.display().to_string())?;
    }
    Ok(())
}
