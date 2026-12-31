//! What an app has beside its own code. No update can bring another one.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::cache::files_in;
use crate::project::Project;

pub(super) type Parts = BTreeMap<String, String>;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Differing {
    pub(super) for_the_store: Vec<String>,
    pub(super) left_out: Vec<String>,
}

pub(super) fn parts_of(project: &Project, result: &Path) -> Result<Parts> {
    let kind = result.extension().unwrap_or_default();
    let mut parts = Parts::new();
    if kind == "apk" || kind == "aab" {
        let mut archive = ZipArchive::new(File::open(result)?)?;
        for index in 0..archive.len() {
            let mut part = archive.by_index(index)?;
            let mut content = Vec::new();
            part.read_to_end(&mut content)?;
            parts.insert(part.name()?.into_owned(), digest(&content));
        }
    } else {
        let bundle = result.with_file_name(format!("{}.app", project.package));
        for file in files_in(&bundle)? {
            let content = fs::read(&file).with_context(|| file.display().to_string())?;
            let name = file.strip_prefix(&bundle)?.display().to_string();
            parts.insert(name, digest(&content));
        }
    }
    let library = format!("lib{}.so", project.library());
    parts.retain(|name, _| !is_code_or_signature(name, &project.package, &library));
    Ok(parts)
}

fn digest(content: &[u8]) -> String {
    aratu_patch::digits_of(&Sha256::digest(content))
}

fn is_code_or_signature(name: &str, package: &str, library: &str) -> bool {
    const SIGNATURES: [&str; 5] = [
        "META-INF/",
        "BUNDLE-METADATA/",
        "_CodeSignature/",
        "Contents/_CodeSignature/",
        "embedded.mobileprovision",
    ];
    let file = name.rsplit('/').next().unwrap_or(name);
    let is_executable = name == package || name == format!("Contents/MacOS/{package}");
    is_executable || file == library || SIGNATURES.iter().any(|start| name.starts_with(start))
}

pub(super) fn differing(before: &Parts, after: &Parts) -> Differing {
    let names = before.keys().chain(after.keys());
    let mut names: Vec<&String> = names
        .filter(|name| before.get(*name) != after.get(*name))
        .collect();
    names.sort();
    names.dedup();
    let (for_the_store, left_out) = names
        .into_iter()
        .cloned()
        .partition(|name| is_for_the_store(name));
    Differing {
        for_the_store,
        left_out,
    }
}

// The code of an app asks for these as it has them. Without a picture or a text of the system it goes on.
fn is_for_the_store(name: &str) -> bool {
    let is_code = [".dex", ".so"].iter().any(|kind| name.ends_with(kind));
    let is_framework = name.starts_with("Frameworks/");
    let is_manifest = ["AndroidManifest.xml", "Info.plist"]
        .iter()
        .any(|manifest| name.rsplit('/').next() == Some(manifest));
    is_code || is_framework || is_manifest && !name.starts_with("PlugIns/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(all: &[(&str, &str)]) -> Parts {
        let all = all.iter();
        all.map(|(name, digest)| ((*name).into(), (*digest).into()))
            .collect()
    }

    #[test]
    fn what_the_code_counts_on_needs_the_store() {
        let before = parts(&[
            ("base/dex/classes.dex", "1"),
            ("base/manifest/AndroidManifest.xml", "1"),
            ("base/res/icon.png", "1"),
            ("base/lib/arm64-v8a/libother.so", "1"),
        ]);
        let mut after = before.clone();
        assert_eq!(differing(&before, &after), Differing::default());
        after.insert("base/res/icon.png".into(), "2".into());
        after.insert("base/res/new.png".into(), "1".into());
        let told = differing(&before, &after);
        assert!(told.for_the_store.is_empty());
        assert_eq!(told.left_out, ["base/res/icon.png", "base/res/new.png"]);
        after.insert("base/dex/classes.dex".into(), "2".into());
        after.remove("base/lib/arm64-v8a/libother.so");
        let told = differing(&before, &after);
        assert_eq!(
            told.for_the_store,
            ["base/dex/classes.dex", "base/lib/arm64-v8a/libother.so"]
        );
    }

    #[test]
    fn the_code_of_an_app_and_its_signature_are_no_parts() {
        let is_one = |name| !is_code_or_signature(name, "boats", "libboats.so");
        for name in ["boats", "Contents/MacOS/boats", "lib/arm64-v8a/libboats.so"] {
            assert!(!is_one(name), "{name}");
        }
        for name in ["META-INF/CERT.RSA", "_CodeSignature/CodeResources"] {
            assert!(!is_one(name), "{name}");
        }
        for name in ["Info.plist", "PlugIns/boatsWidgets.appex/boatsWidgets"] {
            assert!(is_one(name), "{name}");
        }
        assert!(!is_for_the_store("PlugIns/boatsWidgets.appex/Info.plist"));
        assert!(is_for_the_store("Info.plist"));
    }
}
