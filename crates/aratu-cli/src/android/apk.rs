//! Packs an APK with the tools of the SDK, without Gradle.

use std::env;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::MIN_SDK;
use super::manifest;
use super::sdk::{Sdk, java_tool};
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
        collect(directory, "java", &mut sources)?;
    }
    sources.sort();
    let state = state_of(&sources)?;
    let (dex, built_from) = (parts.join("classes.dex"), parts.join("classes.txt"));
    if dex.exists() && fs::read_to_string(&built_from).is_ok_and(|before| before == state) {
        return Ok(dex);
    }

    let classes = parts.join("classes");
    if classes.exists() {
        fs::remove_dir_all(&classes)?;
    }
    let android_jar = sdk.android_jar()?;
    let mut compile = java_tool("javac");
    compile.args(["-nowarn", "-Xlint:-options", "-encoding", "UTF-8"]);
    compile
        .args(["-source", "11", "-target", "11", "-classpath"])
        .arg(&android_jar);
    run(compile.arg("-d").arg(&classes).args(&sources))?;

    let mut compiled = Vec::new();
    collect(&classes, "class", &mut compiled)?;
    let mut convert = sdk.build_tool("d8")?;
    convert.args(["--release", "--min-api", &MIN_SDK.to_string(), "--lib"]);
    convert.arg(&android_jar).arg("--output").arg(parts);
    run(convert.args(&compiled))?;
    fs::write(built_from, state)?;
    Ok(dex)
}

fn state_of(files: &[PathBuf]) -> Result<String> {
    let mut state = String::new();
    for file in files {
        let metadata = fs::metadata(file)?;
        let modified = metadata.modified()?.duration_since(UNIX_EPOCH)?;
        let line = format!(
            "{} {} {}\n",
            file.display(),
            metadata.len(),
            modified.as_nanos()
        );
        state.push_str(&line);
    }
    Ok(state)
}

fn collect(directory: &Path, extension: &str, files: &mut Vec<PathBuf>) -> Result<()> {
    let entries = fs::read_dir(directory).with_context(|| directory.display().to_string())?;
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, extension, files)?;
        } else if path.extension().is_some_and(|found| found == extension) {
            files.push(path);
        }
    }
    Ok(())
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
