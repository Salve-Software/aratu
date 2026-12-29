//! The code of Java in an app, which is that of its crates.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::MIN_SDK;
use super::sdk::{Sdk, java_tool};
use crate::cache::{files_in, remake};
use crate::command::run;
use crate::project::Project;

pub(super) fn compile(project: &Project, sdk: &Sdk, parts: &Path) -> Result<PathBuf> {
    let mut sources = Vec::new();
    for directory in &project.java {
        sources.extend(files_in(directory)?);
    }
    let classes = parts.join("classes");
    remake(&parts.join("classes.txt"), &sources, || {
        if classes.exists() {
            fs::remove_dir_all(&classes)?;
        }
        let mut compile = java_tool("javac");
        compile.args(["-nowarn", "-Xlint:-options", "-encoding", "UTF-8"]);
        compile.args(["-source", "11", "-target", "11", "-classpath"]);
        compile.arg(sdk.android_jar()?).arg("-d").arg(&classes);
        run(compile.args(&sources)).map(drop)
    })?;
    Ok(classes)
}

pub(super) fn pack(project: &Project, sdk: &Sdk, parts: &Path) -> Result<PathBuf> {
    let classes = files_in(&compile(project, sdk, parts)?)?;
    remake(&parts.join("dex.txt"), &classes, || {
        convert(&classes, parts, sdk)
    })?;
    Ok(parts.join("classes.dex"))
}

fn convert(classes: &[PathBuf], to: &Path, sdk: &Sdk) -> Result<()> {
    let mut convert = sdk.build_tool("d8")?;
    convert.args(["--release", "--min-api", &MIN_SDK.to_string(), "--lib"]);
    convert.arg(sdk.android_jar()?).arg("--output").arg(to);
    run(convert.args(classes)).map(drop)
}

// The native code finds these classes by their names.
pub(super) fn rules_for<'a>(classes: impl Iterator<Item = &'a str>) -> String {
    let packages = classes.filter_map(|class| class.rsplit_once('/'));
    let packages: BTreeSet<String> = packages
        .map(|(package, _)| package.replace('/', "."))
        .collect();
    let rule = |package: &String| format!("-keep class {package}.* {{ *; }}\n");
    packages.iter().map(rule).collect()
}
