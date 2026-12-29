//! SDKs of others for Android, with all that they need, from the repositories of Maven.

pub(super) mod archive;
mod gradle;
mod kept;
mod merge;
mod metadata;
mod pom;
mod repository;
mod resolve;
mod symbols;
mod version;

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use super::xml::Element;
use crate::cache::{files_in, remake};
use crate::output::status;
use crate::project::{AndroidSdks, Project};

use archive::Parts;
use kept::{Kept, KeptFile};
use merge::OfSdk;
use metadata::Dependency;
use repository::{Repository, place_of};
use resolve::Found;
use symbols::Numbers;

#[derive(Default)]
pub(super) struct Sdks(Vec<Parts>);

impl Sdks {
    pub(super) fn of(project: &Project, parts: &Path) -> Result<Self> {
        let wanted = &project.android_sdks;
        let mut files = Vec::new();
        for file in &wanted.files {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            files.push((name.into_owned(), file.clone()));
        }
        if !wanted.artifacts.is_empty() {
            files.extend(found(project, parts)?);
        }
        let unpack = |(name, file): (String, PathBuf)| {
            let folder = parts.join("sdks").join(name.replace(':', "-"));
            Parts::of(name, &file, folder)
        };
        files
            .into_iter()
            .map(unpack)
            .collect::<Result<_>>()
            .map(Self)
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

    pub(super) fn folders_of_texts(&self) -> Result<Vec<String>> {
        let mut languages = Vec::new();
        for resources in self.0.iter().filter_map(Parts::resources) {
            for folder in fs::read_dir(resources)? {
                let name = folder?.file_name();
                let of_texts = name.to_str().and_then(|name| name.strip_prefix("values-"));
                languages.extend(of_texts.map(str::to_owned));
            }
        }
        Ok(languages)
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

fn found(project: &Project, parts: &Path) -> Result<Vec<(String, PathBuf)>> {
    let wanted = &project.android_sdks;
    let asked_for = wanted.artifacts.clone();
    let mut repository = Repository::new(folder_for_all_apps(), wanted.repositories.clone());
    let kept = Kept::read(&project.folder)?.filter(|kept| kept.asked_for == asked_for);
    let kept = if let Some(kept) = kept {
        let places: Vec<_> = kept.files.iter().map(place_of_file).collect();
        repository.bring(&places)?;
        kept
    } else {
        status("Finding", "what the SDKs for Android need");
        let kept = find(asked_for, &mut repository)?;
        kept.write(&project.folder)?;
        kept
    };
    let place = |file: &KeptFile| repository.file(&place_of_file(file));
    let files: Vec<PathBuf> = kept.files.iter().map(place).collect();
    let mut inputs = files.clone();
    inputs.push(project.folder.join(kept::FILE));
    remake(&parts.join("sdks-checked.txt"), &inputs, || {
        let mut each = kept.files.iter().zip(&files);
        each.try_for_each(|(kept, file)| check(kept, file))
    })?;
    let names = kept.files.iter().map(|file| file.release.to_string());
    Ok(names.zip(files).collect())
}

fn place_of_file(file: &KeptFile) -> String {
    place_of(&file.release, &file.name)
}

fn find(asked_for: Vec<String>, repository: &mut Repository) -> Result<Kept> {
    let dependencies = asked_for.iter().map(|it| Dependency::parse(it));
    let dependencies = dependencies.collect::<Result<Vec<_>>>()?;
    let found = resolve::resolve(&dependencies, &mut |releases| repository.needs(releases))?;
    let places: Vec<_> = found
        .iter()
        .map(|it| place_of(&it.release, &it.file))
        .collect();
    repository.bring(&places)?;
    let mut files = Vec::new();
    for (
        Found {
            release,
            file: name,
        },
        place,
    ) in found.into_iter().zip(places)
    {
        let file = repository.file(&place);
        if !file.exists() {
            bail!("no repository has {name}, although it tells of it");
        }
        files.push(KeptFile {
            sha256: sum_of(&file)?,
            name,
            release,
        });
    }
    Ok(Kept { asked_for, files })
}

fn check(kept: &KeptFile, file: &Path) -> Result<()> {
    if !file.exists() {
        bail!("no repository has {} anymore", kept.release);
    }
    if sum_of(file)? != kept.sha256 {
        fs::remove_file(file)?;
        let release = &kept.release;
        bail!(
            "{release} is not the file that `{}` was made with",
            kept::FILE
        );
    }
    Ok(())
}

fn sum_of(file: &Path) -> Result<String> {
    let content = fs::read(file).with_context(|| file.display().to_string())?;
    let mut sum = String::new();
    for byte in Sha256::digest(content) {
        write!(sum, "{byte:02x}")?;
    }
    Ok(sum)
}

fn folder_for_all_apps() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    let variable = |name| env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(target_os = "macos") {
        Some(home.join("Library/Caches"))
    } else {
        variable("LOCALAPPDATA").or_else(|| variable("XDG_CACHE_HOME"))
    };
    let folder = folder.unwrap_or_else(|| home.join(".cache"));
    folder.join("aratu/maven")
}
