//! What an APK and a bundle have in common: the manifest, the resources and the code of Java.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use object::{NameOrOrdinal, Object};

use super::code::{self, Code, Told};
use super::sdk::Sdk;
use super::sdks::Sdks;
use super::{languages, manifest, resources};
use crate::cache::write_if_changed;
use crate::command::run;
use crate::project::Project;
use crate::symbols;
use crate::widgets::told_of_missing_code;

const ENTRY: &[u8] = b"Java_dev_aratu_Native_run";
const WIDGETS: &[u8] = b"Java_dev_aratu_widgets_WidgetProvider_register";

pub(super) struct Contents {
    pub(super) libraries: Vec<PathBuf>,
    pub(super) abi: &'static str,
    pub(super) is_debuggable: bool,
}

pub(super) fn check_entries(project: &Project, library: &Path) -> Result<()> {
    let data = fs::read(library)?;
    let (mut has_entry, mut has_widgets) = (false, project.widgets.is_empty());
    for export in object::File::parse(&*data)?.exports()? {
        let export = export?;
        has_entry |= export.name() == NameOrOrdinal::Name(ENTRY);
        has_widgets |= export.name() == NameOrOrdinal::Name(WIDGETS);
    }
    ensure!(
        has_entry,
        "the app would not start on Android: `src/lib.rs` needs the line `aratu::main!(run);`"
    );
    ensure!(has_widgets, told_of_missing_code(&project.widgets));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Binary,
    ProtocolBuffers,
}

pub(super) struct Linked {
    pub(super) archive: PathBuf,
    pub(super) code: Code,
    pub(super) libraries: Vec<PathBuf>,
}

pub(super) fn link(
    project: &Project,
    sdk: &Sdk,
    contents: &Contents,
    format: Format,
    directory: &Path,
) -> Result<Linked> {
    let parts = parts_of(project, directory)?;
    let sdks = Sdks::of(project, &parts)?;
    let manifest = manifest::render(project, contents.is_debuggable);
    fs::write(
        parts.join("AndroidManifest.xml"),
        sdks.manifest_with(manifest, project)?,
    )?;
    let (archive, told) = link_resources(project, sdk, &sdks, format, &parts)?;
    let mut code = code::pack(project, sdk, (&sdks, &told), &parts, contents.is_debuggable)?;
    if let Some(names) = &mut code.names {
        let kept = symbols::directory_for(project, directory).join("mapping.txt");
        fs::create_dir_all(kept.parent().unwrap_or(directory))?;
        fs::copy(&names, &kept)?;
        *names = kept;
    }
    let mut libraries = contents.libraries.clone();
    libraries.extend(sdks.libraries(contents.abi)?);
    Ok(Linked {
        archive,
        code,
        libraries,
    })
}

fn link_resources(
    project: &Project,
    sdk: &Sdk,
    sdks: &Sdks,
    format: Format,
    parts: &Path,
) -> Result<(PathBuf, Told)> {
    let archive = parts.join("linked.zip");
    let mut link = sdk.build_tool("aapt2")?;
    link.arg("link").arg("-o").arg(&archive);
    link.arg("-I").arg(sdk.android_jar()?);
    link.arg("--auto-add-overlay");
    if format == Format::ProtocolBuffers {
        link.arg("--proto-format");
    }
    if !sdks.is_empty()
        && let Some(kept) =
            languages::those_of_app(&project.languages.tags, &sdks.folders_of_texts()?)
    {
        link.arg("-c").arg(kept);
    }
    for of_sdk in sdks.last_first() {
        if let Some(assets) = of_sdk.assets() {
            link.arg("-A").arg(assets);
        }
    }
    let of_sdks = resources::compile_those_of_sdks(sdks, sdk, parts)?;
    for resources in of_sdks
        .into_iter()
        .chain(resources::compile(project, sdk, parts)?)
    {
        link.arg("-R").arg(resources);
    }
    let [numbers, rules] = ["linked.txt", "linked.pro"].map(|name| parts.join(name));
    link.arg("--output-text-symbols").arg(&numbers);
    link.arg("--proguard").arg(&rules);
    run(link
        .arg("--manifest")
        .arg(parts.join("AndroidManifest.xml")))?;
    let told = Told {
        numbers: parts.join("R.txt"),
        rules: parts.join("named.pro"),
    };
    write_if_changed(&told.numbers, &fs::read(numbers)?)?;
    write_if_changed(&told.rules, &fs::read(rules)?)?;
    Ok((archive, told))
}

impl Linked {
    // Each file that goes in beside what was linked, with the place where an APK has it.
    pub(super) fn dex(&self) -> impl Iterator<Item = (String, &PathBuf)> {
        let name = |number: usize| match number {
            0 => "classes.dex".into(),
            number => format!("classes{}.dex", number + 1),
        };
        let numbered = self.code.dex.iter().enumerate();
        numbered.map(move |(number, file)| (name(number), file))
    }
}

pub(super) fn parts_of(project: &Project, directory: &Path) -> Result<PathBuf> {
    let parts = directory.join(format!("{}-apk", project.package));
    fs::create_dir_all(&parts)?;
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn a_library_without_an_entry_is_refused_with_the_line_that_it_needs() {
        let program = std::env::current_exe().expect("this test");
        let refused = check_entries(&project("boats"), &program).expect_err("it is no app");
        assert!(refused.to_string().contains("aratu::main!(run);"));
    }
}
