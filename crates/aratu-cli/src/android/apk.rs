//! Packs an APK with the tools of the SDK, without Gradle.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::package::{self, Contents, Format, Linked};
use super::sdk::Sdk;
use super::signing::Key;
use crate::command::run;
use crate::output::warn;
use crate::project::Project;

pub(super) fn pack(
    project: &Project,
    sdk: &Sdk,
    contents: &Contents,
    directory: &Path,
) -> Result<PathBuf> {
    let is_debuggable = contents.is_debuggable;
    let linked = package::link(project, sdk, is_debuggable, Format::Binary, directory)?;
    add_files(&linked, contents)?;

    let apk = directory.join(format!("{}.apk", project.package));
    let mut align = sdk.build_tool("zipalign")?;
    run(align
        .args(["-f", "-P", "16", "4"])
        .args([&linked.archive, &apk]))?;
    let upload = if is_debuggable { None } else { Key::upload()? };
    if upload.is_none() && !is_debuggable {
        warn(
            "Signed",
            "with the debug key. Set ARATU_KEYSTORE to publish the app",
        );
    }
    upload.map_or_else(Key::debug, Ok)?.sign_apk(sdk, &apk)?;
    Ok(apk)
}

fn add_files(linked: &Linked, contents: &Contents) -> Result<()> {
    let file = File::options()
        .read(true)
        .write(true)
        .open(&linked.archive)?;
    let mut archive = ZipWriter::new_append(file)?;
    let options = SimpleFileOptions::default();
    let small = options.compression_method(CompressionMethod::Deflated);
    for (place, file) in linked.dex() {
        archive.start_file(place, small)?;
        io::copy(&mut File::open(file)?, &mut archive)?;
    }
    for (place, content) in &linked.code.data {
        archive.start_file(place, small)?;
        archive.write_all(content)?;
    }
    for library in &contents.libraries {
        let name = library.file_name().unwrap_or_default().to_string_lossy();
        let whole = options.compression_method(CompressionMethod::Stored);
        archive.start_file(format!("lib/{}/{name}", contents.abi), whole)?;
        io::copy(&mut File::open(library)?, &mut archive)?;
    }
    archive.finish()?;
    Ok(())
}
