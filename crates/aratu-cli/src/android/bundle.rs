//! Packs an Android App Bundle, from which Google Play makes the APK of each device.
//! <https://developer.android.com/guide/app-bundle/app-bundle-format>

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::package::{self, Contents, Format};
use super::sdk::Sdk;
use super::signing::Key;
use crate::output::warn;
use crate::project::Project;

// The rules of this version of `bundletool` are the ones that Google Play follows.
const BUNDLETOOL_VERSION: &str = "1.18.3";
const SYMBOLS: &str = "BUNDLE-METADATA/com.android.tools.build.debugsymbols";
const NAMES_OF_CLASSES: &str = "BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map";
const PAGES_OF_16_KB: u8 = 2;
const ARM64_V8A: u8 = 3;
const X86_64: u8 = 6;

pub(super) fn pack(
    project: &Project,
    sdk: &Sdk,
    contents: &Contents,
    symbols: &[PathBuf],
    directory: &Path,
) -> Result<PathBuf> {
    let linked = package::link(project, sdk, contents, Format::ProtocolBuffers, directory)?;
    let bundle = directory.join(format!("{}.aab", project.package));
    let mut archive = ZipWriter::new(File::create(&bundle)?);
    let options = SimpleFileOptions::default();

    archive.start_file("BundleConfig.pb", options)?;
    archive.write_all(&configuration())?;
    let mut parts = ZipArchive::new(File::open(&linked.archive)?)?;
    for index in 0..parts.len() {
        let part = parts.by_index_raw(index)?;
        let name = place_of(&part.name()?);
        archive.raw_copy_file_rename(part, name)?;
    }
    archive.start_file("base/native.pb", options)?;
    archive.write_all(&native_libraries(contents.abi))?;

    for (place, content) in &linked.code.data {
        archive.start_file(format!("base/root/{place}"), options)?;
        archive.write_all(content)?;
    }
    let mut add = |file: &Path, place: String| -> Result<()> {
        archive.start_file(place, options)?;
        io::copy(&mut File::open(file)?, &mut archive)?;
        Ok(())
    };
    for (name, file) in linked.dex() {
        add(file, format!("base/dex/{name}"))?;
    }
    let named = |file: &Path, place: &str| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        format!("{place}/{}/{name}", contents.abi)
    };
    for library in &linked.libraries {
        add(library, named(library, "base/lib"))?;
    }
    for file in symbols {
        add(file, named(file, SYMBOLS))?;
    }
    if let Some(names) = &linked.code.names {
        add(names, NAMES_OF_CLASSES.into())?;
    }
    archive.finish()?;

    match Key::upload()? {
        Some(key) => key.sign_bundle(&bundle)?,
        None => warn(
            "Unsigned",
            "Google Play asks for a signature: set ARATU_KEYSTORE",
        ),
    }
    Ok(bundle)
}

fn place_of(part: &str) -> String {
    match part {
        "AndroidManifest.xml" => "base/manifest/AndroidManifest.xml".into(),
        _ => format!("base/{part}"),
    }
}

// Messages of Protocol Buffers: the number of each field with its type, and then its value.
fn message(field: u8, value: &[u8]) -> Vec<u8> {
    let length = u8::try_from(value.len())
        .ok()
        .filter(|length| *length < 128);
    let length = length.expect("the messages of a bundle are short");
    [&[field << 3 | 2, length], value].concat()
}

fn number(field: u8, value: u8) -> [u8; 2] {
    [field << 3, value]
}

fn configuration() -> Vec<u8> {
    let version = message(2, BUNDLETOOL_VERSION.as_bytes());
    let uncompressed_libraries = [number(1, 1), number(2, PAGES_OF_16_KB)].concat();
    let optimizations = message(2, &uncompressed_libraries);
    [message(1, &version), message(2, &optimizations)].concat()
}

fn native_libraries(abi: &str) -> Vec<u8> {
    let alias = if abi == "x86_64" { X86_64 } else { ARM64_V8A };
    let path = message(1, format!("lib/{abi}").as_bytes());
    let targeting = message(2, &message(1, &number(1, alias)));
    message(1, &[path, targeting].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_goes_where_a_bundle_has_it() {
        assert_eq!(
            place_of("AndroidManifest.xml"),
            "base/manifest/AndroidManifest.xml"
        );
        assert_eq!(place_of("resources.pb"), "base/resources.pb");
        assert_eq!(place_of("res/icon.png"), "base/res/icon.png");
    }

    #[test]
    fn the_libraries_are_told_as_protocol_buffers() {
        let expected = b"\x0a\x15\x0a\x0dlib/arm64-v8a\x12\x04\x0a\x02\x08\x03";
        assert_eq!(native_libraries("arm64-v8a"), expected);
    }
}
