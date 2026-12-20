//! Compiles the shaders into a Metal library at build time, so a process does not compile them
//! from source when it starts. Without the Metal toolchain the build still works: the source is
//! compiled at run time instead.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=src/quad.metal");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(aratu_metallib)");

    let target = env::var("TARGET").unwrap_or_default();
    // The oldest system the library has to load on: the one the build targets, or rustc's own
    // default where nothing sets it.
    let oldest = |variable: &str, default: &str| {
        println!("cargo::rerun-if-env-changed={variable}");
        env::var(variable).unwrap_or_else(|_| default.to_owned())
    };
    let (sdk, deployment) = if target.ends_with("-apple-ios-sim") || target == "x86_64-apple-ios" {
        let ios = oldest("IPHONEOS_DEPLOYMENT_TARGET", "13.0");
        (
            "iphonesimulator",
            format!("-mios-simulator-version-min={ios}"),
        )
    } else if target.ends_with("-apple-ios") {
        let ios = oldest("IPHONEOS_DEPLOYMENT_TARGET", "13.0");
        ("iphoneos", format!("-mios-version-min={ios}"))
    } else if target.ends_with("-apple-darwin") {
        let macos = oldest("MACOSX_DEPLOYMENT_TARGET", "11.0");
        ("macosx", format!("-mmacosx-version-min={macos}"))
    } else {
        return;
    };
    let Some(out) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let (air, library) = (out.join("quad.air"), out.join("quad.metallib"));
    let compiled = xcrun(sdk, "metal", |command| {
        command
            .arg(&deployment)
            .arg("-c")
            .arg("src/quad.metal")
            .arg("-o")
            .arg(&air);
    }) && xcrun(sdk, "metallib", |command| {
        command.arg(&air).arg("-o").arg(&library);
    });
    if compiled && exists(&library) {
        println!("cargo::rustc-cfg=aratu_metallib");
    } else {
        println!("cargo::warning=no Metal toolchain: the shaders will be compiled at run time");
    }
}

fn xcrun(sdk: &str, tool: &str, arguments: impl FnOnce(&mut Command)) -> bool {
    let mut command = Command::new("xcrun");
    command.args(["-sdk", sdk, tool]);
    arguments(&mut command);
    command.output().is_ok_and(|output| output.status.success())
}

fn exists(path: &Path) -> bool {
    path.metadata().is_ok_and(|file| file.len() > 0)
}
