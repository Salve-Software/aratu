//! The Swift and the Objective-C that an app has beside its Rust.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};
use plist::Dictionary;

use super::sdks::copy;
use super::{System, catalog};
use crate::command::run;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Extension,
    Framework,
}

pub(super) struct Code<'a> {
    pub(super) system: System,
    pub(super) kind: Kind,
    pub(super) name: &'a str,
    pub(super) oldest: &'a str,
}

impl Code<'_> {
    fn tool(&self, name: &str) -> Command {
        let mut tool = Command::new("xcrun");
        tool.args(["--sdk", self.system.sdk(), name, "-target"]);
        tool.arg(self.system.target_of_clang(self.oldest));
        tool
    }

    pub(super) fn compile(
        &self,
        files: &[PathBuf],
        search_paths: &[String],
        work: &Path,
    ) -> Result<Vec<PathBuf>> {
        let of_kind = |kind| files.iter().filter(move |file| is_of_kind(file, kind));
        let is_extension = self.kind == Kind::Extension;
        let mut objects = Vec::new();
        for source in of_kind("m") {
            let name = source.file_stem().unwrap_or_default().to_string_lossy();
            let object = work.join(format!("{}-{name}.m.o", self.name));
            let mut clang = self.tool("clang");
            clang.args(["-fobjc-arc", "-fmodules", "-Os", "-c"]);
            clang.args(is_extension.then_some("-fapplication-extension"));
            clang.args(search_paths).arg(source);
            run(clang.arg("-o").arg(&object))?;
            objects.push(object);
        }
        let sources: Vec<_> = of_kind("swift").collect();
        if !sources.is_empty() {
            let object = work.join(format!("{}.swift.o", self.name));
            let mut swift = self.tool("swiftc");
            swift.args(["-parse-as-library", "-O", "-wmo", "-c"]);
            swift.args(["-module-name", &module_of(self.name)]);
            swift.args(is_extension.then_some("-application-extension"));
            for header in of_kind("h").filter(|header| is_bridge(header)) {
                swift.arg("-import-objc-header").arg(header);
            }
            swift.args(search_paths).args(sources);
            run(swift.arg("-o").arg(&object))?;
            objects.push(object);
        }
        if objects.is_empty() {
            bail!("no `.swift` and no `.m` for {}", self.name);
        }
        Ok(objects)
    }

    pub(super) fn link(
        &self,
        objects: &[PathBuf],
        for_the_linker: &[String],
        binary: &Path,
    ) -> Result<()> {
        let mut link = self.tool("swiftc");
        link.arg(match self.kind {
            Kind::Extension => "-application-extension",
            Kind::Framework => "-emit-library",
        });
        link.args(objects);
        for argument in ["-dead_strip", "-x"]
            .map(String::from)
            .iter()
            .chain(for_the_linker)
        {
            link.args(["-Xlinker", argument]);
        }
        run(link.arg("-o").arg(binary)).map(drop)
    }

    // Beside the sources are the pictures and the texts that they show.
    pub(super) fn add_resources(
        &self,
        files: &[PathBuf],
        folder: &Path,
        work: &Path,
        made: &Path,
    ) -> Result<Dictionary> {
        let catalog_of = |file: &Path| {
            let inside = file.ancestors().take_while(|around| *around != folder);
            let mut catalogs = inside.filter(|around| is_of_kind(around, "xcassets"));
            catalogs.next().map(Path::to_owned)
        };
        let information = folder.join("Info.plist");
        let is_shipped = |file: &&PathBuf| {
            let is_for_the_tools = is_source(file) || is_of_kind(file, "entitlements");
            !is_for_the_tools && **file != information && catalog_of(file).is_none()
        };
        let shipped: Vec<_> = files.iter().filter(is_shipped).cloned().collect();
        copy(&shipped, folder, made)?;
        let mut catalogs: Vec<_> = files.iter().filter_map(|file| catalog_of(file)).collect();
        catalogs.dedup();
        if catalogs.is_empty() {
            return Ok(Dictionary::new());
        }
        catalog::compile(&catalogs, self.system, self.oldest, &[], work, made)
    }
}

pub(super) fn split_names(binary: &Path, names: &Path) -> Result<()> {
    let mut split = Command::new("xcrun");
    run(split.arg("dsymutil").arg(binary).arg("-o").arg(names))?;
    run(Command::new("xcrun").arg("strip").arg(binary)).map(drop)
}

// By the name that Xcode gives to the one whose functions Swift may call.
fn is_bridge(header: &Path) -> bool {
    let name = header.file_stem().unwrap_or_default().to_string_lossy();
    name.ends_with("-Bridging-Header")
}

pub(super) fn module_of(name: &str) -> String {
    let is_allowed = |letter: char| letter.is_ascii_alphanumeric();
    name.replace(|letter| !is_allowed(letter), "_")
}

pub(super) fn is_source(file: &Path) -> bool {
    ["swift", "m", "h"]
        .iter()
        .any(|kind| is_of_kind(file, kind))
}

pub(super) fn is_of_kind(file: &Path, kind: &str) -> bool {
    file.extension().is_some_and(|known| known == kind)
}
