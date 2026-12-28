//! Checks the tools that each platform needs.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::android::{self, sdk::Sdk, sdk::java_tool};
#[cfg(target_os = "macos")]
use crate::apple;
use crate::command::run;
use crate::output::{status, warn};

struct Check {
    platform: &'static str,
    name: &'static str,
    find: fn() -> Result<String>,
}

const CHECKS: &[Check] = &[
    Check {
        platform: "Rust",
        name: "compiler",
        find: || run(Command::new("rustc").arg("--version")),
    },
    #[cfg(target_os = "macos")]
    Check {
        platform: "iOS",
        name: "Xcode",
        find: || {
            run(Command::new("xcodebuild").arg("-version")).map(|text| text.replace('\n', " "))
        },
    },
    #[cfg(target_os = "macos")]
    Check {
        platform: "iOS",
        name: "simulators",
        find: || Ok(apple::simulator::all()?.len().to_string()),
    },
    #[cfg(target_os = "macos")]
    Check {
        platform: "iOS",
        name: "Rust target",
        find: || installed_target(apple::SIMULATOR),
    },
    Check {
        platform: "Android",
        name: "SDK",
        find: || Ok(Sdk::find()?.directory().display().to_string()),
    },
    Check {
        platform: "Android",
        name: "platform",
        find: || Ok(name_of_parent(&Sdk::find()?.android_jar()?)),
    },
    Check {
        platform: "Android",
        name: "NDK",
        find: || Ok(Sdk::find()?.compilers()?.display().to_string()),
    },
    Check {
        platform: "Android",
        name: "build tools",
        find: || run(Sdk::find()?.build_tool("d8")?.arg("--version")),
    },
    Check {
        platform: "Android",
        name: "Java",
        find: || run(java_tool("javac").arg("-version")).context("install a JDK, 17 or newer"),
    },
    Check {
        platform: "Android",
        name: "Rust target",
        find: || installed_target(android::ARM),
    },
];

pub(crate) fn check() {
    for check in CHECKS {
        match (check.find)() {
            Ok(found) => {
                let found = found.lines().next().unwrap_or_default();
                status(check.platform, format!("{}: {found}", check.name));
            }
            Err(reason) => warn(check.platform, format!("{}: {reason:#}", check.name)),
        }
    }
}

fn installed_target(target: &str) -> Result<String> {
    let directory =
        run(Command::new("rustc").args(["--print", "target-libdir", "--target", target]))?;
    if !Path::new(directory.trim()).is_dir() {
        bail!("missing: run `rustup target add {target}`");
    }
    Ok(target.to_owned())
}

fn name_of_parent(file: &Path) -> String {
    let directory = file.parent().and_then(Path::file_name).unwrap_or_default();
    directory.to_string_lossy().into_owned()
}
