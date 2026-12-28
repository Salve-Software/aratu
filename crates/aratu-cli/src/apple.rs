//! iOS and macOS: the toolchain of cargo and the app bundles.

mod bundle;
mod entitlements;
mod framework;
mod icon;
mod languages;
mod privacy;
pub(crate) mod signing;
pub(crate) mod simulator;
mod store;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::cargo::{Output, Toolchain};
use crate::project::Project;
use crate::{Destination, Platform, symbols};

pub(crate) const SIMULATOR: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-apple-ios-sim"
} else {
    "x86_64-apple-ios"
};
const PHONE: &str = "aarch64-apple-ios";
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

    fn toolchain(self, project: &Project) -> Result<Toolchain> {
        let deployment = ("IPHONEOS_DEPLOYMENT_TARGET".into(), OLDEST_IOS.into());
        Ok(match self {
            Self::Mac => Toolchain::default(),
            Self::Simulator => Toolchain {
                target: Some(SIMULATOR),
                environment: vec![deployment],
                link_arguments: entitlements::link_arguments(project)?,
                ..Toolchain::default()
            },
            Self::Phone => Toolchain {
                target: Some(PHONE),
                environment: vec![deployment],
                ..Toolchain::default()
            },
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

pub(crate) fn build(
    project: &Project,
    platform: Platform,
    to: Destination,
    profile: &str,
) -> Result<PathBuf> {
    let system = match (platform, to) {
        (_, Destination::AnotherApp) => return framework::build(project, profile),
        (Platform::Ios, Destination::Devices) => System::Simulator,
        (Platform::Ios, Destination::Store) => System::Phone,
        (_, Destination::Devices) => System::Mac,
        (_, Destination::Store) => bail!("an app for the Mac App Store cannot be built yet"),
    };
    let toolchain = system.toolchain(project)?;
    let executable = toolchain.build_for_release(project, Output::Executable, profile)?;
    let directory = executable.parent().unwrap_or(Path::new("."));
    keep_symbols(project, &executable, directory)?;
    let bundle = bundle::create(project, &executable, system, directory)?;
    match to {
        Destination::Store => store::pack(project, &bundle, directory),
        Destination::Devices | Destination::AnotherApp => Ok(bundle),
    }
}

fn keep_symbols(project: &Project, executable: &Path, directory: &Path) -> Result<()> {
    let made = executable
        .with_extension("dSYM")
        .join("Contents/Resources/DWARF");
    let kept = symbols::directory_for(project, directory);
    fs::create_dir_all(&kept)?;
    for file in crate::cache::files_in(&made)? {
        let name = executable.file_name().unwrap_or_default();
        fs::copy(file, kept.join(name))?;
    }
    Ok(())
}
