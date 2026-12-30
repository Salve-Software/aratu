//! The code of Java in an app: that of its crates, and that of its SDKs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::slice;

use anyhow::{Context, Result, bail};
use zip::ZipArchive;

use super::sdk::{Sdk, java_tool};
use super::sdks::Sdks;
use super::{MIN_SDK, widgets};
use crate::cache::{files_in, remake, remake_folder, write_if_changed};
use crate::command::run;
use crate::project::Project;

const RULES: &str = include_str!("../../templates/shrinker.pro");
const SERVICES: &str = "META-INF/services/";
const FOR_COMPILERS: [&str; 3] = [".kotlin_metadata", ".proto", "DebugProbesKt.bin"];

pub(super) type Files = BTreeMap<String, Vec<u8>>;

pub(super) struct Code {
    pub(super) dex: Vec<PathBuf>,
    pub(super) data: Files,
    pub(super) names: Option<PathBuf>,
}

// What the linker of the resources tells: their numbers, and which classes they and the manifest name.
pub(super) struct Told {
    pub(super) numbers: PathBuf,
    pub(super) rules: PathBuf,
}

pub(super) fn compile(project: &Project, sdk: &Sdk, sdks: &Sdks, parts: &Path) -> Result<PathBuf> {
    let mut sources = Vec::new();
    for directory in &project.java {
        sources.extend(files_in(directory)?);
    }
    sources.extend(widgets::write_classes(
        project,
        &parts.join("widgets-java"),
    )?);
    let (classes, jars) = (parts.join("classes"), sdks.jars());
    let inputs = [&sources[..], &jars].concat();
    remake(&parts.join("classes.txt"), &inputs, || {
        if classes.exists() {
            fs::remove_dir_all(&classes)?;
        }
        compile_to(&classes, &sources, &jars, sdk)
    })?;
    Ok(classes)
}

fn compile_to(classes: &Path, sources: &[PathBuf], jars: &[PathBuf], sdk: &Sdk) -> Result<()> {
    fs::create_dir_all(classes)?;
    if sources.is_empty() {
        return Ok(());
    }
    let android = sdk.android_jar()?;
    let path = std::env::join_paths([&android].into_iter().chain(jars))?;
    let mut compile = java_tool("javac");
    compile.args(["-nowarn", "-Xlint:-options", "-encoding", "UTF-8"]);
    compile.args(["-source", "11", "-target", "11", "-classpath"]);
    compile.arg(path).arg("-d").arg(classes);
    run(compile.args(sources)).map(drop)
}

pub(super) fn pack(
    project: &Project,
    sdk: &Sdk,
    (sdks, told): (&Sdks, &Told),
    parts: &Path,
    is_debuggable: bool,
) -> Result<Code> {
    let own = compile(project, sdk, sdks, parts)?;
    if sdks.is_empty() {
        let classes = files_in(&own)?;
        remake(&parts.join("dex.txt"), &classes, || {
            convert(&classes, parts, sdk)
        })?;
        return Ok(Code {
            dex: vec![parts.join("classes.dex")],
            data: Files::new(),
            names: None,
        });
    }
    let of_resources = parts.join("sdks-r");
    let jars = sdks.jars();
    let inputs = [slice::from_ref(&told.numbers), &jars].concat();
    remake_folder(&of_resources, "", &inputs, || {
        let listed = fs::read_to_string(&told.numbers)?;
        let sources = sdks.write_classes(&listed, &of_resources.join("java"))?;
        compile_to(&of_resources.join("classes"), &sources, &[], sdk)
    })?;
    let mut classes = files_in(&own)?;
    classes.extend(files_in(&of_resources.join("classes"))?);
    if is_debuggable {
        convert_apart(&classes, &jars, parts, sdk)
    } else {
        let mut rules = vec![rules_of_app(&own, parts)?, told.rules.clone()];
        rules.extend(project.android_sdks.rules.iter().cloned());
        rules.extend(sdks.rules());
        shrink(&classes, &jars, &rules, (parts, sdk))
    }
}

fn convert(classes: &[PathBuf], to: &Path, sdk: &Sdk) -> Result<()> {
    let mut convert = sdk.build_tool("d8")?;
    convert.args(["--release", "--min-api", &MIN_SDK.to_string(), "--lib"]);
    convert.arg(sdk.android_jar()?).arg("--output").arg(to);
    run_converter(convert.args(classes))
}

fn run_converter(command: &mut Command) -> Result<()> {
    let Err(error) = run(command) else {
        return Ok(());
    };
    let told = format!("{error:#}");
    let functions_that_it_was_in = told.find("\nCompilation failed");
    bail!(
        "{}",
        &told[..functions_that_it_was_in.unwrap_or(told.len())]
    )
}

fn convert_apart(classes: &[PathBuf], jars: &[PathBuf], parts: &Path, sdk: &Sdk) -> Result<Code> {
    let (of_sdks, of_app) = (parts.join("sdks-dex"), parts.join("app-dex"));
    remake_folder(&of_sdks, "", jars, || convert(jars, &of_sdks, sdk))?;
    remake_folder(&of_app, "", classes, || convert(classes, &of_app, sdk))?;
    let mut dex = files_in(&of_app)?;
    dex.extend(files_in(&of_sdks)?);
    let mut data = Files::new();
    for jar in jars {
        add_data(&mut data, jar).with_context(|| jar.display().to_string())?;
    }
    let names = None;
    Ok(Code { dex, data, names })
}

fn add_data(data: &mut Files, archive: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(File::open(archive)?)?;
    for index in 0..archive.len() {
        let mut part = archive.by_index(index)?;
        let place = part.name()?.into_owned();
        if part.is_dir() || !is_read_by_code(&place) {
            continue;
        }
        let mut content = Vec::new();
        part.read_to_end(&mut content)?;
        if place.starts_with(SERVICES) {
            let all = data.entry(place).or_default();
            all.extend(content);
            all.push(b'\n');
        } else {
            data.entry(place).or_insert(content);
        }
    }
    Ok(())
}

fn is_read_by_code(place: &str) -> bool {
    let is_code = ["class", "dex"].iter().any(|kind| is_of_kind(place, kind));
    let is_of_archive = place.starts_with("META-INF/") && !place.starts_with(SERVICES);
    let is_for_compilers = FOR_COMPILERS.iter().any(|ending| place.ends_with(ending));
    !(is_code || is_of_archive || is_for_compilers)
}

fn is_of_kind(place: &str, kind: &str) -> bool {
    let extension = Path::new(place).extension();
    extension.is_some_and(|extension| extension == kind)
}

fn rules_of_app(own: &Path, parts: &Path) -> Result<PathBuf> {
    let mut names = Vec::new();
    for file in files_in(own)? {
        let inside = file.strip_prefix(own)?.iter();
        let place: Vec<_> = inside.map(|part| part.to_string_lossy()).collect();
        names.push(place.join("/"));
    }
    let file = parts.join("own-rules.pro");
    let own = rules_for(names.iter().map(String::as_str));
    write_if_changed(&file, format!("{RULES}{own}").as_bytes())?;
    Ok(file)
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

fn shrink(
    classes: &[PathBuf],
    jars: &[PathBuf],
    rules: &[PathBuf],
    (parts, sdk): (&Path, &Sdk),
) -> Result<Code> {
    let folder = parts.join("shrunk");
    let (packed, names) = (folder.join("code.zip"), folder.join("mapping.txt"));
    let inputs = [classes, jars, rules].concat();
    remake_folder(&folder, "", &inputs, || {
        let mut shrink: Command = java_tool("java");
        shrink.arg("-cp").arg(sdk.shrinker()?);
        shrink.args(["com.android.tools.r8.R8", "--release", "--min-api"]);
        shrink
            .arg(MIN_SDK.to_string())
            .arg("--lib")
            .arg(sdk.android_jar()?);
        for rules in rules {
            shrink.arg("--pg-conf").arg(rules);
        }
        shrink.arg("--pg-map-output").arg(&names);
        shrink.arg("--output").arg(&packed).args(classes).args(jars);
        run_converter(&mut shrink)
    })?;
    let mut code = Code {
        dex: Vec::new(),
        data: Files::new(),
        names: Some(names),
    };
    let mut archive = ZipArchive::new(File::open(&packed)?)?;
    for index in 0..archive.len() {
        let mut part = archive.by_index(index)?;
        let place = part.name()?.into_owned();
        if is_of_kind(&place, "dex") {
            let file = folder.join(&place);
            std::io::copy(&mut part, &mut File::create(&file)?)?;
            code.dex.push(file);
        }
    }
    add_data(&mut code.data, &packed)?;
    Ok(code)
}
