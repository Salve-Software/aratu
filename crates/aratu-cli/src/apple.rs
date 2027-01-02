//! iOS and macOS: the toolchain of cargo and the app bundles.

mod assets;
mod bundle;
mod catalog;
mod code;
mod entitlements;
mod extension;
mod framework;
mod languages;
mod libraries;
mod privacy;
mod sdks;
pub(crate) mod signing;
pub(crate) mod simulator;
mod store;
mod variables;
mod widgets;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use sdks::Sdks;

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::updates::Kind;
use crate::{Destination, Platform, symbols};

pub(crate) const SIMULATOR: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-apple-ios-sim"
} else {
    "x86_64-apple-ios"
};
pub(crate) const PHONE: &str = "aarch64-apple-ios";
// The linker of Xcode refuses the libraries that Rust stripped, if their names are not aligned.
const UNSTRIPPED: &str = "profile.dev.package.aratu-dylib.strip='none'";
const OLDEST_IOS: &str = "16.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Mac,
    Simulator,
    Phone,
}

impl System {
    fn is_ios(self) -> bool {
        self != Self::Mac
    }

    fn sdk(self) -> &'static str {
        match self {
            Self::Mac => "macosx",
            Self::Simulator => "iphonesimulator",
            Self::Phone => "iphoneos",
        }
    }

    fn platform(self) -> &'static str {
        match self {
            Self::Mac => "MacOSX",
            Self::Simulator => "iPhoneSimulator",
            Self::Phone => "iPhoneOS",
        }
    }

    fn architecture(self) -> &'static str {
        if self == Self::Phone || cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86_64"
        }
    }

    fn target_of_clang(self, oldest: &str) -> String {
        let variant = match self {
            Self::Simulator => "-simulator",
            Self::Phone | Self::Mac => "",
        };
        format!("{}-apple-ios{oldest}{variant}", self.architecture())
    }

    fn toolchain(self, project: &Project) -> Result<Toolchain> {
        if self == Self::Mac {
            return Ok(Toolchain::default());
        }
        let mut link_arguments = Sdks::prepare(project, self)?.link_arguments();
        if self == Self::Simulator {
            let directory = project.target_directory.join("entitlements");
            let asked = entitlements::of_app(project, "")?;
            link_arguments.extend(entitlements::link_arguments(&directory, asked)?);
        }
        let deployment = ("IPHONEOS_DEPLOYMENT_TARGET".into(), OLDEST_IOS.into());
        Ok(Toolchain {
            target: Some(if self == Self::Phone {
                PHONE
            } else {
                SIMULATOR
            }),
            environment: vec![deployment],
            link_arguments,
            ..Toolchain::default()
        })
    }
}

pub(crate) fn desktop_toolchain() -> Toolchain {
    Toolchain {
        development_config: vec![UNSTRIPPED.into()],
        ..Toolchain::default()
    }
}

pub(crate) fn development_toolchain(project: &Project) -> Result<Toolchain> {
    let mut toolchain = System::Simulator.toolchain(project)?;
    toolchain.development_config.push(UNSTRIPPED.into());
    let directory = toolchain.standard_library_directory()?;
    let search_path = format!("-Wl,-rpath,{}", directory.display());
    toolchain.link_arguments.push(search_path);
    Ok(toolchain)
}

pub(crate) fn build(project: &Project, kind: Kind<'_>, folder: Option<&Path>) -> Result<PathBuf> {
    let Kind {
        platform,
        to,
        profile,
    } = kind;
    let system = match (platform, to) {
        (_, Destination::AnotherApp) => return framework::build(project, profile),
        (Platform::Ios, Destination::Devices) => System::Simulator,
        (Platform::Ios, Destination::Store) => System::Phone,
        (_, Destination::Devices) => System::Mac,
        (_, Destination::Store) => bail!("an app for the Mac App Store cannot be built yet"),
    };
    let toolchain = system.toolchain(project)?;
    let executable = toolchain.build_for_release(project, Output::Executable, profile)?;
    let directory = folder.or(executable.parent()).unwrap_or(Path::new("."));
    keep_symbols(project, &executable.with_extension("dSYM"), directory)?;
    let bundle = bundle::create(project, &executable, (system, profile), directory)?;
    match to {
        Destination::Store => store::pack(project, &bundle, directory),
        Destination::Devices | Destination::AnotherApp => Ok(bundle),
    }
}

fn keep_symbols(project: &Project, made: &Path, directory: &Path) -> Result<()> {
    let kept = symbols::directory_for(project, directory);
    fs::create_dir_all(&kept)?;
    for file in crate::cache::files_in(&made.join("Contents/Resources/DWARF"))? {
        let name = made.file_stem().unwrap_or_default();
        fs::copy(file, kept.join(name))?;
    }
    Ok(())
}
