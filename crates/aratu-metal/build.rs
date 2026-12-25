//! Translates the shared shaders to Metal and compiles them. Without the Metal toolchain they are
//! compiled at run time.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use naga::back::msl;
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, Interpolation, Module, ResourceBinding, ScalarKind, TypeInner};

// naga asks for a buffer with the lengths of the arrays, which nothing reads without bounds checks.
const UNUSED_SIZES: u8 = 3;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(aratu_metallib, stills)");
    let is_simulator = env::var("CARGO_CFG_TARGET_ABI").is_ok_and(|abi| abi == "sim");
    if is_simulator || env::var_os("CARGO_FEATURE_STILLS").is_some() {
        println!("cargo::rustc-cfg=stills");
    }
    let Some(sdk) = Sdk::of(&env::var("TARGET").unwrap_or_default()) else {
        return;
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let [source, air, library] =
        ["metal", "air", "metallib"].map(|end| out.join("shaders").with_extension(end));
    let files = ["layer", "shapes", "quad", "picture", "glyph", "canvas"].map(|name| {
        let path = format!("../aratu-render/src/shaders/{name}.wgsl");
        println!("cargo::rerun-if-changed={path}");
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    });
    fs::write(&source, translate(&files.concat())).expect("a writable OUT_DIR");

    let compiled = sdk.run("metal", |command| {
        (command.arg(&sdk.deployment).arg("-c").arg(&source))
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

fn translate(source: &str) -> String {
    let mut module =
        wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    interpolate(&mut module);
    let capabilities = Capabilities::IMMEDIATES | Capabilities::LINEAR_INTERPOLATION;
    let info = Validator::new(ValidationFlags::all(), capabilities)
        .validate(&module)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    let place = |group, binding, target| (ResourceBinding { group, binding }, target);
    let buffer = |slot| msl::BindTarget {
        buffer: Some(slot),
        ..Default::default()
    };
    let resources = msl::EntryPointResources {
        resources: [
            place(1, 0, buffer(0)),
            place(1, 1, buffer(1)),
            place(
                0,
                0,
                msl::BindTarget {
                    texture: Some(0),
                    ..Default::default()
                },
            ),
            place(
                0,
                1,
                msl::BindTarget {
                    sampler: Some(msl::BindSamplerTarget::Inline(0)),
                    ..Default::default()
                },
            ),
        ]
        .into(),
        immediates_buffer: Some(2),
        sizes_buffer: Some(UNUSED_SIZES),
    };
    let names = module.entry_points.iter().map(|entry| entry.name.clone());
    let options = msl::Options {
        lang_version: (2, 2),
        per_entry_point_map: names.map(|name| (name, resources.clone())).collect(),
        inline_samplers: vec![msl::sampler::InlineSampler {
            mag_filter: msl::sampler::Filter::Linear,
            min_filter: msl::sampler::Filter::Linear,
            ..Default::default()
        }],
        fake_missing_bindings: false,
        ..Default::default()
    };
    let (text, _) = msl::write_string(&module, &info, &options, &msl::PipelineOptions::default())
        .expect("a valid module has a Metal form");
    text
}

// Apple's GPUs take longer with an input that is `flat`.
fn interpolate(module: &mut Module) {
    let types: Vec<_> = module.types.iter().map(|(handle, _)| handle).collect();
    for handle in types {
        let mut kind = module.types[handle].clone();
        let TypeInner::Struct { members, .. } = &mut kind.inner else {
            continue;
        };
        for member in members {
            let is_float = module.types[member.ty].inner.scalar_kind() == Some(ScalarKind::Float);
            if let Some(Binding::Location { interpolation, .. }) = &mut member.binding
                && is_float
            {
                *interpolation = Some(Interpolation::Linear);
            }
        }
        if module.types[handle] != kind {
            module.types.replace(handle, kind);
        }
    }
}
