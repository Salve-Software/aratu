//! What an APK and a bundle have in common: the manifest, the resources and the code of Java.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use object::{NameOrOrdinal, Object};

use super::sdk::{Sdk, java_tool};
use super::{MIN_SDK, manifest, resources};
use crate::cache::{files_in, remake};
use crate::command::run;
use crate::project::Project;

const ENTRY: &[u8] = b"Java_dev_aratu_Native_run";

pub(super) struct Contents {
    pub(super) libraries: Vec<PathBuf>,
    pub(super) abi: &'static str,
    pub(super) is_debuggable: bool,
}

pub(super) fn check_entry(library: &Path) -> Result<()> {
    let data = fs::read(library)?;
    for export in object::File::parse(&*data)?.exports()? {
        if export?.name() == NameOrOrdinal::Name(ENTRY) {
            return Ok(());
        }
    }
    bail!("the app would not start on Android: `src/lib.rs` needs the line `aratu::main!(run);`")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Binary,
    ProtocolBuffers,
}

pub(super) struct Linked {
    pub(super) archive: PathBuf,
    pub(super) classes: PathBuf,
}

pub(super) fn link(
    project: &Project,
    sdk: &Sdk,
    is_debuggable: bool,
    format: Format,
    directory: &Path,
) -> Result<Linked> {
    let parts = directory.join(format!("{}-apk", project.package));
    fs::create_dir_all(&parts)?;
    let manifest = parts.join("AndroidManifest.xml");
    fs::write(&manifest, manifest::render(project, is_debuggable))?;
    let classes = compile_java(&project.java, sdk, &parts)?;

    let archive = parts.join("linked.zip");
    let mut link = sdk.build_tool("aapt2")?;
    link.arg("link").arg("-o").arg(&archive);
    link.arg("-I").arg(sdk.android_jar()?);
    link.arg("--auto-add-overlay");
    if format == Format::ProtocolBuffers {
        link.arg("--proto-format");
    }
    for resources in resources::compile(project, sdk, &parts)? {
        link.arg("-R").arg(resources);
    }
    run(link.arg("--manifest").arg(&manifest))?;
    Ok(Linked { archive, classes })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_without_an_entry_is_refused_with_the_line_that_it_needs() {
        let program = std::env::current_exe().expect("this test");
        let refused = check_entry(&program).expect_err("it is no app");
        assert!(refused.to_string().contains("aratu::main!(run);"));
    }
}
