//! Packs an APK with the tools of the SDK, without Gradle.

use std::env;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::MIN_SDK;
use super::sdk::{Sdk, java_tool};
use super::{manifest, resources};
use crate::cache::{files_in, remake};
use crate::command::run;
use crate::output::warn;
use crate::project::Project;

const DEBUG_PASSWORD: &str = "android";
const DEBUG_ALIAS: &str = "androiddebugkey";

pub(super) struct Contents {
    pub(super) libraries: Vec<PathBuf>,
    pub(super) abi: &'static str,
    pub(super) is_debuggable: bool,
}

pub(super) fn pack(
    project: &Project,
    sdk: &Sdk,
    contents: &Contents,
    directory: &Path,
) -> Result<PathBuf> {
    let parts = directory.join(format!("{}-apk", project.package));
    fs::create_dir_all(&parts)?;
    let manifest = parts.join("AndroidManifest.xml");
    fs::write(&manifest, manifest::render(project, contents.is_debuggable))?;
    let classes = compile_java(&project.java, sdk, &parts)?;

    let unaligned = parts.join("unaligned.apk");
    let mut link = sdk.build_tool("aapt2")?;
    link.arg("link").arg("-o").arg(&unaligned);
    link.arg("-I").arg(sdk.android_jar()?);
    link.arg("--auto-add-overlay");
    for resources in resources::compile(project, sdk, &parts)? {
        link.arg("-R").arg(resources);
    }
    run(link.arg("--manifest").arg(&manifest))?;
    add_files(&unaligned, &classes, contents)?;

    let apk = directory.join(format!("{}.apk", project.package));
    let mut align = sdk.build_tool("zipalign")?;
    run(align.args(["-f", "-P", "16", "4"]).args([&unaligned, &apk]))?;
    sign(sdk, &apk, contents.is_debuggable)?;
    Ok(apk)
}

fn add_files(apk: &Path, classes: &Path, contents: &Contents) -> Result<()> {
    let file = File::options().read(true).write(true).open(apk)?;
    let mut archive = ZipWriter::new_append(file)?;
    let options = SimpleFileOptions::default();
    archive.start_file(
        "classes.dex",
        options.compression_method(CompressionMethod::Deflated),
    )?;
    io::copy(&mut File::open(classes)?, &mut archive)?;
    for library in &contents.libraries {
        let name = library.file_name().unwrap_or_default().to_string_lossy();
        archive.start_file(
            format!("lib/{}/{name}", contents.abi),
            options.compression_method(CompressionMethod::Stored),
        )?;
        io::copy(&mut File::open(library)?, &mut archive)?;
    }
    archive.finish()?;
    Ok(())
}

fn compile_java(directories: &[PathBuf], sdk: &Sdk, parts: &Path) -> Result<PathBuf> {
    let mut sources = Vec::new();
    for directory in directories {
        sources.extend(files_in(directory)?);
    }
    remake(&parts.join("classes.txt"), &sources, || {
        let classes = parts.join("classes");
        if classes.exists() {
            fs::remove_dir_all(&classes)?;
        }
        let android_jar = sdk.android_jar()?;
        let mut compile = java_tool("javac");
        compile.args(["-nowarn", "-Xlint:-options", "-encoding", "UTF-8"]);
        compile.args(["-source", "11", "-target", "11", "-classpath"]);
        compile.arg(&android_jar).arg("-d").arg(&classes);
        run(compile.args(&sources))?;

        let mut convert = sdk.build_tool("d8")?;
        convert.args(["--release", "--min-api", &MIN_SDK.to_string(), "--lib"]);
        convert.arg(&android_jar).arg("--output").arg(parts);
        run(convert.args(files_in(&classes)?)).map(drop)
    })?;
    Ok(parts.join("classes.dex"))
}

fn sign(sdk: &Sdk, apk: &Path, is_debuggable: bool) -> Result<()> {
    let chosen = env::var_os("ARATU_KEYSTORE").map(PathBuf::from);
    let password = env::var("ARATU_KEYSTORE_PASSWORD");
    let mut sign = sdk.build_tool("apksigner")?;
    sign.arg("sign").arg("--ks");
    if let Some(keystore) = chosen.filter(|_| !is_debuggable) {
        password.context("ARATU_KEYSTORE_PASSWORD is not set")?;
        sign.arg(keystore)
            .args(["--ks-pass", "env:ARATU_KEYSTORE_PASSWORD"]);
    } else {
        if !is_debuggable {
            warn(
                "Signed",
                "with the debug key. Set ARATU_KEYSTORE to publish the app",
            );
        }
        sign.arg(debug_keystore()?);
        sign.args(["--ks-pass", &format!("pass:{DEBUG_PASSWORD}")]);
    }
    run(sign.arg(apk))?;
    Ok(())
}

fn debug_keystore() -> Result<PathBuf> {
    let home = env::home_dir().context("this user has no home directory")?;
    let keystore = home.join(".android/debug.keystore");
    if !keystore.exists() {
        fs::create_dir_all(home.join(".android"))?;
        let mut create = java_tool("keytool");
        create.args(["-genkeypair", "-keyalg", "RSA", "-keysize", "2048"]);
        create.args(["-validity", "10000", "-alias", DEBUG_ALIAS]);
        create.args(["-storepass", DEBUG_PASSWORD, "-keypass", DEBUG_PASSWORD]);
        create.args(["-dname", "CN=Android Debug,O=Android,C=US", "-keystore"]);
        run(create.arg(&keystore))?;
    }
    Ok(keystore)
}
