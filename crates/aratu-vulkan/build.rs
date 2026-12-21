//! Compiles the shaders to SPIR-V, so that no app carries a shader compiler.

use std::path::Path;
use std::{env, fs};

use naga::back::spv;
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    for name in ["quad", "picture", "glyph"] {
        let source = format!("src/{name}.wgsl");
        println!("cargo::rerun-if-changed={source}");
        let source = fs::read_to_string(source).expect("the shader is next to its module");
        let bytes: Vec<u8> = compile(&source).flat_map(u32::to_ne_bytes).collect();
        fs::write(Path::new(&out).join(format!("{name}.spv")), bytes).expect("a writable OUT_DIR");
    }
}

/// The SPIR-V 1.0 words of a WGSL module, with its two entry points and no names.
fn compile(source: &str) -> impl Iterator<Item = u32> {
    let module =
        wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES)
        .validate(&module)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    let options = spv::Options {
        flags: spv::WriterFlags::empty(),
        ..Default::default()
    };
    spv::write_vec(&module, &info, &options, None)
        .expect("a valid module has a SPIR-V form")
        .into_iter()
}
