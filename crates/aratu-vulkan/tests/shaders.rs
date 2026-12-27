//! Translates the shaders of `aratu-render` to SPIR-V. An app builds what is in `src/shaders.spv`, and
//! not this translator.

use std::fs;
use std::path::Path;

use naga::back::spv;
use naga::compact::{KeepUnused, compact};
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

#[test]
fn the_vulkan_shaders_are_those_in_wgsl() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("aratu-render");
    let files = ["layer", "shapes", "quad", "picture", "glyph", "canvas"].map(|name| {
        let path = crates.join(format!("src/shaders/{name}.wgsl"));
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    });
    let words = translate(&files.concat());
    let translated: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders.spv");
    if std::env::var_os("ARATU_WRITE_SHADERS").is_some() {
        fs::write(&file, &translated).expect("a writable file");
    }
    let committed = fs::read(&file).unwrap_or_default();
    assert!(
        committed == translated,
        "the shaders changed: `ARATU_WRITE_SHADERS=1 cargo test -p aratu-vulkan --test shaders` \
         writes src/shaders.spv"
    );
}

fn translate(source: &str) -> Vec<u32> {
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
    spv::write_vec(&module, &info, &options, None).expect("a valid module has a SPIR-V form")
}
