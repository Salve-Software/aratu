//! Packs the app as an `.aar`, with which an app in Java or Kotlin shows it.
//! <https://developer.android.com/studio/projects/android-library#aar-contents>

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::code::{self, Files};
use super::package::{self, Contents};
use super::sdk::Sdk;
use super::sdks::Sdks;
use super::{MIN_SDK, manifest, resources};
use crate::cache::files_in;
use crate::command::run;
use crate::output::status;
use crate::project::Project;

const MANIFEST: &str = "AndroidManifest.xml";
const NAMES: &str = "R.txt";

pub(super) fn pack(
    project: &Project,
    sdk: &Sdk,
    contents: &Contents,
    directory: &Path,
) -> Result<PathBuf> {
    let parts = package::parts_of(project, directory)?.join("library");
    fs::create_dir_all(&parts)?;
    fs::write(parts.join(MANIFEST), manifest::render_library(project))?;
    let names = names_of_resources(project, sdk, &parts)?;
    let sdks = Sdks::of(project, &parts)?;
    let classes = read_all(&code::compile(project, sdk, &sdks, &parts)?)?;

    let mut files = resources_in(&resources::folders_of_code(project, &parts)?)?;
    if let Some(kept) = kept_resources(&names) {
        let place = format!("res/raw/{}_keep.xml", project.library());
        files.insert(place, kept.into_bytes());
    }
    for library in &contents.libraries {
        let name = library.file_name().unwrap_or_default().to_string_lossy();
        files.insert(format!("jni/{}/{name}", contents.abi), fs::read(library)?);
    }
    files.insert(MANIFEST.into(), fs::read(parts.join(MANIFEST))?);
    files.insert(NAMES.into(), names.into_bytes());
    let rules = code::rules_for(classes.keys().map(String::as_str));
    files.insert("proguard.txt".into(), rules.into_bytes());
    files.insert("classes.jar".into(), zipped(&classes)?);

    let made = project.library_directory();
    fs::create_dir_all(&made)?;
    let made = made.join(format!("{}.aar", project.package));
    fs::write(&made, zipped(&files)?)?;
    let needs = format!("of the app that shows it has `minSdk {MIN_SDK}` or a later one");
    status("build.gradle", needs);
    for artifact in &project.android_sdks.artifacts {
        let needs = format!("of that app has `implementation(\"{artifact}\")` too");
        status("build.gradle", needs);
    }
    for file in &project.android_sdks.files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let needs =
            format!("of that app has `implementation(files(\"libs/{name}\"))` too, and the file");
        status("build.gradle", needs);
    }
    Ok(made)
}

fn zipped(files: &Files) -> Result<Vec<u8>> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (place, content) in files {
        archive.start_file(place, SimpleFileOptions::default())?;
        archive.write_all(content)?;
    }
    Ok(archive.finish()?.into_inner())
}

fn read_all(directory: &Path) -> Result<Files> {
    let read = |file: PathBuf| {
        let inside = file.strip_prefix(directory)?.iter();
        let place: Vec<_> = inside.map(|part| part.to_string_lossy()).collect();
        Ok((place.join("/"), fs::read(&file)?))
    };
    files_in(directory)?.into_iter().map(read).collect()
}

fn resources_in(directories: &[PathBuf]) -> Result<Files> {
    let mut resources = Files::new();
    for (number, directory) in directories.iter().enumerate() {
        for (mut place, content) in read_all(directory)? {
            if place.starts_with("values") {
                place = place.replace(".xml", &format!("_{number}.xml"));
            }
            resources.insert(format!("res/{place}"), content);
        }
    }
    Ok(resources)
}

fn names_of_resources(project: &Project, sdk: &Sdk, parts: &Path) -> Result<String> {
    let names = parts.join(NAMES);
    fs::write(&names, "")?;
    let mut link = sdk.build_tool("aapt2")?;
    link.arg("link").arg("-o").arg(parts.join("linked.zip"));
    link.arg("-I").arg(sdk.android_jar()?);
    link.arg("--auto-add-overlay");
    for resources in resources::compile_those_of_crates(project, sdk, parts)? {
        link.arg("-R").arg(resources);
    }
    link.arg("--manifest").arg(parts.join(MANIFEST));
    run(link.arg("--output-text-symbols").arg(&names))?;
    Ok(fs::read_to_string(names)?)
}

// The code of Java finds them by their names, so the build of the other app would take them for unused.
fn kept_resources(names: &str) -> Option<String> {
    let reference = |line: &str| {
        let mut words = line.strip_prefix("int ")?.split(' ');
        let (kind, name) = (words.next()?, words.next()?);
        (kind != "styleable").then(|| format!("@{kind}/{name}"))
    };
    let references: Vec<String> = names.lines().filter_map(reference).collect();
    let namespace = "http://schemas.android.com/tools";
    let kept = references.join(",");
    let element = format!("<resources xmlns:tools=\"{namespace}\" tools:keep=\"{kept}\" />\n");
    (!references.is_empty()).then_some(element)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_is_found_by_its_name_gets_another_one_or_is_left_out() {
        let classes = [
            "dev/aratu/Native.class",
            "dev/aratu/Around$1.class",
            "dev/aratu/media/Sounds.class",
        ];
        let rules = "-keep class dev.aratu.* { *; }\n-keep class dev.aratu.media.* { *; }\n";
        assert_eq!(code::rules_for(classes.into_iter()), rules);

        let names = "int drawable aratu_play 0x7f010000\nint[] styleable Bar { 0x7f020000 }\n\
            int styleable Bar_size 0\nint string aratu_name 0x7f030000\n";
        let kept = kept_resources(names).expect("two of them");
        assert!(kept.contains(" tools:keep=\"@drawable/aratu_play,@string/aratu_name\" "));
        assert_eq!(kept_resources(""), None);
    }

    #[test]
    fn two_crates_may_name_a_file_of_values_alike() {
        let folder = std::env::temp_dir().join(format!("aratu-aar-{}", std::process::id()));
        let directories = ["one", "two"].map(|name| folder.join(name));
        for directory in &directories {
            for kind in ["values", "drawable"] {
                fs::create_dir_all(directory.join(kind)).expect("a folder");
                let from = directory.display().to_string();
                fs::write(directory.join(kind).join("own.xml"), from).expect("a file");
            }
        }
        let resources = resources_in(&directories).expect("their files");
        let places: Vec<&str> = resources.keys().map(String::as_str).collect();
        let all = [
            "res/drawable/own.xml",
            "res/values/own_0.xml",
            "res/values/own_1.xml",
        ];
        assert_eq!(places, all);
        let last = directories[1].display().to_string();
        assert_eq!(resources["res/drawable/own.xml"], last.into_bytes());
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
