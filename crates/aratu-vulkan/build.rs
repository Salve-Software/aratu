//! Compiles the shaders to SPIR-V, so that no app carries a shader compiler.

use std::path::Path;
use std::{env, fs};

use naga::back::spv;
use naga::compact::{KeepUnused, compact};
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let read = |path: &str| {
        println!("cargo::rerun-if-changed={path}");
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let shaders = "../aratu-render/src/shaders";
    let shared = read("src/layer.wgsl") + &read(&format!("{shaders}/shapes.wgsl"));
    for name in ["quad", "picture", "glyph"] {
        let source = format!("{shared}{}", read(&format!("{shaders}/{name}.wgsl")));
        let bytes: Vec<u8> = compile(&source).flat_map(u32::to_ne_bytes).collect();
        fs::write(Path::new(&out).join(format!("{name}.spv")), bytes).expect("a writable OUT_DIR");
    }
}

/// The SPIR-V 1.0 words of a WGSL module, with what its two entry points use and no names.
fn compile(source: &str) -> impl Iterator<Item = u32> {
    let mut module =
        wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    let validate = |module: &_| {
        Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES)
            .validate(module)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)))
    };
    validate(&module);
    compact(&mut module, KeepUnused::No);
    let info = validate(&module);
    let options = spv::Options {
        flags: spv::WriterFlags::empty(),
        ..Default::default()
    };
    spv::write_vec(&module, &info, &options, None)
        .expect("a valid module has a SPIR-V form")
        .into_iter()
}
