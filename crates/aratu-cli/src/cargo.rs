//! Builds the app with cargo.

use std::fmt;
use std::fs;
use std::io::{BufReader, IsTerminal, stderr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use cargo_metadata::diagnostic::DiagnosticLevel;
use cargo_metadata::{Artifact, Message, TargetKind};

use crate::project::Project;
use crate::{command, sqlite};

pub(crate) const DEFAULT_PROFILE: &str = "release";
const FRAMEWORK_LIBRARY: &str = "aratu_dylib";
const PAINTER: &str = "aratu-raster";
const BUILT_FOR_SIZE: [&str; 20] = [
    "aratu-android",
    "aratu-auth",
    "aratu-biometrics",
    "aratu-camera",
    "aratu-location",
    "aratu-media",
    "aratu-microphone",
    "aratu-notifications",
    "aratu-pdf",
    "aratu-push",
    "aratu-refresh",
    "aratu-shell",
    "aratu-svg",
    "aratu-system",
    "aratu-transfers",
    "aratu-web",
    "aratu-widgets",
    "harfrust",
    "jni",
    sqlite::PACKAGE,
];

#[derive(Clone, Debug, Default)]
pub(crate) struct Toolchain {
    pub(crate) target: Option<&'static str>,
    pub(crate) config: Vec<String>,
    pub(crate) development_config: Vec<String>,
    pub(crate) environment: Vec<(String, PathBuf)>,
    pub(crate) features: Vec<&'static str>,
    pub(crate) link_arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Executable,
    Library,
    StaticLibrary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Shown,
    Hidden,
}

pub(crate) struct Built {
    pub(crate) file: PathBuf,
    pub(crate) framework: Option<PathBuf>,
}

#[derive(Debug)]
pub(crate) struct BuildErrors(pub(crate) Vec<String>);

impl fmt::Display for BuildErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the app does not build")
    }
}

impl std::error::Error for BuildErrors {}

impl Toolchain {
    pub(crate) fn build_for_development(
        &self,
        project: &Project,
        output: Output,
        progress: Progress,
    ) -> Result<Built> {
        let mut command = self.command(project, output);
        if progress == Progress::Hidden {
            command.arg("--quiet");
        }
        command.args(["--features", "aratu/dynamic", "--target-dir"]);
        command.arg(project.development_directory());
        for config in &self.development_config {
            command.args(["--config", config]);
        }
        self.build(command, project, output)
    }

    pub(crate) fn build_for_release(
        &self,
        project: &Project,
        output: Output,
        profile: &str,
    ) -> Result<PathBuf> {
        let mut command = self.command(project, output);
        command.args(["--profile", profile]);
        for setting in self.settings_for_symbols(output) {
            command.args(["--config", &format!("profile.{profile}.{setting}")]);
        }
        let sources = [&sources_of_the_standard_library()?];
        let folders = project.folders_of_packages.iter().chain(sources);
        command.args(["--config", &flags_that_leave_out(folders)]);
        for level in levels(project, output, profile) {
            command.args(["--config", &format!("profile.{profile}.{level}")]);
        }
        Ok(self.build(command, project, output)?.file)
    }

    // The names of functions are kept apart from the app, to read the reports of its crashes.
    fn settings_for_symbols(&self, output: Output) -> [&'static str; 3] {
        let is_for_apple = self.target.map_or(cfg!(target_vendor = "apple"), |target| {
            target.contains("-apple-")
        });
        if is_for_apple {
            [
                "debug='line-tables-only'",
                "split-debuginfo='packed'",
                match output {
                    Output::Executable => "strip='symbols'",
                    Output::Library | Output::StaticLibrary => "strip='none'",
                },
            ]
        } else {
            [
                "debug='line-tables-only'",
                "split-debuginfo='off'",
                "strip='none'",
            ]
        }
    }

    pub(crate) fn standard_library_directory(&self) -> Result<PathBuf> {
        let mut command = Command::new("rustc");
        command.args(["--print", "target-libdir"]);
        if let Some(target) = self.target {
            command.args(["--target", target]);
        }
        Ok(command::run(&mut command)?.trim().into())
    }

    pub(crate) fn standard_library(&self) -> Result<PathBuf> {
        let directory = self.standard_library_directory()?;
        let mut files = fs::read_dir(&directory)?
            .flatten()
            .map(|entry| entry.path());
        let is_std = |file: &PathBuf| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            name.contains("std-") && is_dynamic_library(file)
        };
        files
            .find(is_std)
            .with_context(|| format!("no dynamic standard library in {}", directory.display()))
    }

    fn command(&self, project: &Project, output: Output) -> Command {
        let mut command = Command::new("cargo");
        let format = if stderr().is_terminal() {
            "json-diagnostic-rendered-ansi"
        } else {
            "json"
        };
        command.args(["rustc", "--message-format", format]);
        command.args(["--package", &project.package]);
        match output {
            Output::Executable => command.args(["--bin", &project.package]),
            Output::Library => command.args(["--lib", "--crate-type", "cdylib"]),
            Output::StaticLibrary => command.args(["--lib", "--crate-type", "staticlib"]),
        };
        if let Some(target) = self.target {
            command.args(["--target", target]);
        }
        for config in &self.config {
            command.args(["--config", config]);
        }
        for feature in &self.features {
            command.args(["--features", feature]);
        }
        let environment = self.environment.iter();
        command.envs(environment.map(|(name, value)| (name, value)));
        command
    }

    fn build(&self, mut command: Command, project: &Project, output: Output) -> Result<Built> {
        if !self.link_arguments.is_empty() {
            command.arg("--");
        }
        for argument in &self.link_arguments {
            command.args(["-C", &format!("link-arg={argument}")]);
        }
        let mut cargo = command
            .stdout(Stdio::piped())
            .spawn()
            .context("cannot run `cargo`")?;
        let messages = BufReader::new(cargo.stdout.take().expect("the output is piped"));
        let (mut file, mut framework) = (None, None);
        let mut errors = Vec::new();
        for message in Message::parse_stream(messages) {
            let artifact = match message? {
                Message::CompilerArtifact(artifact) => artifact,
                Message::CompilerMessage(told) => {
                    let text = told.message.rendered.unwrap_or_default();
                    eprint!("{text}");
                    if told.message.level == DiagnosticLevel::Error {
                        errors.push(without_colors(&text));
                    }
                    continue;
                }
                _ => continue,
            };
            if artifact.target.name == FRAMEWORK_LIBRARY {
                framework = dynamic_library(&artifact);
            } else if artifact.package_id == project.id {
                file = file.or_else(|| output.file_of(&artifact));
            }
        }
        if !cargo.wait()?.success() {
            bail!(BuildErrors(errors));
        }
        let file = file.with_context(|| format!("cargo built no {output:?}"))?;
        Ok(Built { file, framework })
    }
}

impl Output {
    fn file_of(self, artifact: &Artifact) -> Option<PathBuf> {
        match self {
            Self::Executable => artifact.executable.clone().map(Into::into),
            _ if artifact.target.kind.contains(&TargetKind::Bin) => None,
            Self::Library => dynamic_library(artifact),
            Self::StaticLibrary => {
                let mut files = artifact.filenames.iter();
                let library = files.find(|file| file.extension() == Some("a"));
                library.map(|file| file.clone().into())
            }
        }
    }
}

// An extension draws one picture now and then, and its code is in the app a second time. A profile that somebody
// chose is left as it is.
fn levels(project: &Project, output: Output, profile: &str) -> Vec<String> {
    if output == Output::StaticLibrary && profile == DEFAULT_PROFILE {
        let painter = format!("package.{PAINTER}.opt-level=3");
        return vec!["opt-level='z'".into(), painter];
    }
    let is_used = |package: &&&str| project.dependencies.contains(**package);
    let for_size = BUILT_FOR_SIZE.iter().filter(is_used);
    let level = |package| format!("package.{package}.opt-level='s'");
    for_size.map(level).collect()
}

fn sources_of_the_standard_library() -> Result<PathBuf> {
    let mut command = Command::new("rustc");
    let sysroot = command::run(command.args(["--print", "sysroot"]))?;
    Ok(Path::new(sysroot.trim()).join("lib/rustlib/src/rust"))
}

// An app has the paths of its sources, for its panics. They would tell the name of who built it.
fn flags_that_leave_out<'a>(folders: impl Iterator<Item = &'a PathBuf>) -> String {
    let flags = folders.map(|folder| format!("--remap-path-prefix={}=", folder.display()));
    let flags: Vec<String> = flags.collect();
    format!("target.'cfg(all())'.rustflags={flags:?}")
}

fn without_colors(text: &str) -> String {
    let mut parts = text.split('\x1b');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |plain, part| {
        plain + part.split_once('m').map_or("", |(_color, rest)| rest)
    })
}

fn dynamic_library(artifact: &Artifact) -> Option<PathBuf> {
    let mut files = artifact.filenames.iter().map(|file| file.as_std_path());
    files.find(|file| is_dynamic_library(file)).map(Into::into)
}

fn is_dynamic_library(file: &Path) -> bool {
    let extension = file.extension().and_then(|extension| extension.to_str());
    matches!(extension, Some("dylib" | "so" | "dll"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn paths_of_sources_start_at_their_packages() {
        let folders = ["/home/ana/.cargo/registry/src/index-1", "/home/ana/tide"];
        let folders = folders.map(PathBuf::from);
        let flags = flags_that_leave_out(folders.iter());
        assert_eq!(
            flags,
            "target.'cfg(all())'.rustflags=[\"--remap-path-prefix=/home/ana/.cargo/registry/src/index-1=\", \
             \"--remap-path-prefix=/home/ana/tide=\"]"
        );
    }

    #[test]
    fn an_error_is_told_to_the_app_without_the_colors_of_the_terminal() {
        let colored = "\x1b[1m\x1b[91merror[E0425]\x1b[0m\x1b[1m: cannot find `total`\x1b[0m\n";
        assert_eq!(
            without_colors(colored),
            "error[E0425]: cannot find `total`\n"
        );
        assert_eq!(without_colors("plain"), "plain");
    }

    #[test]
    fn an_extension_is_as_small_as_can_be_unless_a_profile_is_chosen() {
        let mut project = project("boats");
        project.dependencies.insert("aratu-web".into());
        let of_app = levels(&project, Output::Executable, DEFAULT_PROFILE);
        assert_eq!(of_app, ["package.aratu-web.opt-level='s'"]);
        let of_extension = levels(&project, Output::StaticLibrary, DEFAULT_PROFILE);
        assert_eq!(of_extension[0], "opt-level='z'");
        assert_eq!(levels(&project, Output::StaticLibrary, "quick"), of_app);
    }

    #[test]
    fn apps_are_built_for_size_where_the_examples_are() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
        let manifest = fs::read_to_string(workspace).expect("the workspace");
        let told = manifest.split("[profile.ship.package.").skip(1);
        let mut examples: Vec<&str> = told.filter_map(|rest| rest.split(']').next()).collect();
        examples.push(sqlite::PACKAGE);
        examples.sort_unstable();
        assert_eq!(examples, BUILT_FOR_SIZE);
    }
}
