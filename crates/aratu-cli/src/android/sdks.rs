//! SDKs of others for Android.

pub(super) mod archive;
mod merge;
mod symbols;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::xml::Element;
use crate::cache::files_in;
use crate::project::{AndroidSdks, Project};

use archive::Parts;
use merge::OfSdk;
use symbols::Numbers;

#[derive(Default)]
pub(super) struct Sdks(Vec<Parts>);

impl Sdks {
    pub(super) fn of(project: &Project, parts: &Path) -> Result<Self> {
        let unpack = |file: &PathBuf| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let folder = parts.join("sdks").join(&*name);
            Parts::of(name.into_owned(), file, folder)
        };
        let files = project.android_sdks.files.iter();
        files.map(unpack).collect::<Result<_>>().map(Self)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    // An earlier SDK counts more than a later one, and the linker takes the last of two.
    pub(super) fn last_first(&self) -> impl Iterator<Item = &Parts> {
        self.0.iter().rev()
    }

    pub(super) fn jars(&self) -> Vec<PathBuf> {
        self.0.iter().flat_map(|parts| parts.jars.clone()).collect()
    }

    pub(super) fn libraries(&self, abi: &str) -> Result<Vec<PathBuf>> {
        let folders = self.0.iter().filter_map(|parts| parts.libraries(abi));
        let mut libraries = Vec::new();
        for folder in folders {
            libraries.extend(files_in(&folder)?);
        }
        Ok(libraries)
    }

    pub(super) fn rules(&self) -> Vec<PathBuf> {
        self.0.iter().filter_map(Parts::rules).collect()
    }

    pub(super) fn manifest_with(&self, app: String, project: &Project) -> Result<String> {
        if self.is_empty() {
            return Ok(app);
        }
        let mut manifests = Vec::new();
        for parts in &self.0 {
            if let Some(manifest) = parts.manifest()? {
                let name = parts.name.clone();
                manifests.push(OfSdk { name, manifest });
            }
        }
        let AndroidSdks {
            placeholders,
            without,
            ..
        } = &project.android_sdks;
        let mut known = placeholders.clone();
        for name in ["applicationId", "packageName"] {
            known.insert(name.into(), project.identifiers.android.clone());
        }
        let app = Element::read(&app)?;
        Ok(merge::merge(app, manifests, &known, without)?.to_string())
    }

    // By these classes the SDKs find their resources.
    pub(super) fn write_classes(
        &self,
        told_by_linker: &str,
        folder: &Path,
    ) -> Result<Vec<PathBuf>> {
        let mut of_packages: BTreeMap<String, String> = BTreeMap::new();
        for parts in &self.0 {
            if let (Some(symbols), Some(manifest)) = (parts.symbols(), parts.manifest()?) {
                let package = manifest.attribute("package").unwrap_or_default();
                let of_package = of_packages.entry(package.to_owned()).or_default();
                of_package.push_str(&fs::read_to_string(symbols)?);
                of_package.push('\n');
            }
        }
        let numbers = Numbers::of_app(told_by_linker);
        let mut written = Vec::new();
        for (package, symbols) in of_packages {
            if symbols.trim().is_empty() || package.is_empty() {
                continue;
            }
            let folder = folder.join(package.replace('.', "/"));
            fs::create_dir_all(&folder)?;
            let file = folder.join("R.java");
            fs::write(&file, numbers.class_of(&package, &symbols))?;
            written.push(file);
        }
        Ok(written)
    }
}
