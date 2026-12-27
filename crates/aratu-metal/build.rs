//! Compiles the shaders. Without the Metal toolchain they are compiled at run time.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCE: &str = "src/shaders.metal";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={SOURCE}");
    println!("cargo::rustc-check-cfg=cfg(aratu_metallib, hosted, stills)");
    let is_ios = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "ios");
    if is_ios && env::var_os("CARGO_FEATURE_HOSTED").is_some() {
        println!("cargo::rustc-cfg=hosted");
    }
    let is_simulator = env::var("CARGO_CFG_TARGET_ABI").is_ok_and(|abi| abi == "sim");
    if is_simulator || env::var_os("CARGO_FEATURE_STILLS").is_some() {
        println!("cargo::rustc-cfg=stills");
    }
    let Some(sdk) = Sdk::of(&env::var("TARGET").unwrap_or_default()) else {
        return;
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let [air, library] = ["air", "metallib"].map(|end| out.join("shaders").with_extension(end));
    let compiled = sdk.run("metal", |command| {
        (command.arg(&sdk.deployment).arg("-c").arg(SOURCE))
            .arg("-o")
            .arg(&air);
    }) && sdk.run("metallib", |command| {
        command.arg(&air).arg("-o").arg(&library);
    });
    if compiled && exists(&library) {
        println!("cargo::rustc-cfg=aratu_metallib");
    } else {
        println!("cargo::warning=no Metal toolchain: the shaders will be compiled at run time");
    }
}

struct Sdk {
    name: &'static str,
    deployment: String,
}

impl Sdk {
    fn of(target: &str) -> Option<Self> {
        let oldest_system = |variable: &str, default: &str| {
            println!("cargo::rerun-if-env-changed={variable}");
            env::var(variable).unwrap_or_else(|_| default.to_owned())
        };
        let ios = || oldest_system("IPHONEOS_DEPLOYMENT_TARGET", "13.0");
        let (name, deployment) = match target {
            _ if target.ends_with("-apple-ios-sim") || target == "x86_64-apple-ios" => (
                "iphonesimulator",
                format!("-mios-simulator-version-min={}", ios()),
            ),
            _ if target.ends_with("-apple-ios") => {
                ("iphoneos", format!("-mios-version-min={}", ios()))
            }
            _ if target.ends_with("-apple-darwin") => {
                let macos = oldest_system("MACOSX_DEPLOYMENT_TARGET", "11.0");
                ("macosx", format!("-mmacosx-version-min={macos}"))
            }
            _ => return None,
        };
        Some(Self { name, deployment })
    }

    fn run(&self, tool: &str, arguments: impl FnOnce(&mut Command)) -> bool {
        let mut command = Command::new("xcrun");
        command.args(["-sdk", self.name, tool]);
        arguments(&mut command);
        command.output().is_ok_and(|output| output.status.success())
    }
}

fn exists(path: &Path) -> bool {
    path.metadata().is_ok_and(|file| file.len() > 0)
}
