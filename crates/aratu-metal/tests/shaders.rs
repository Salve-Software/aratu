//! Translates the shaders of `aratu-render` to Metal. An app builds what is in `src/shaders.metal`,
//! and not this translator.

use std::fs;
use std::path::Path;

use naga::back::msl;
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, Interpolation, Module, ResourceBinding, ScalarKind, TypeInner};

// naga asks for a buffer with the lengths of the arrays, which nothing reads without bounds checks.
const UNUSED_SIZES: u8 = 3;

#[test]
fn the_metal_shaders_are_those_in_wgsl() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("aratu-render");
    let files = ["layer", "shapes", "quad", "picture", "glyph", "canvas"].map(|name| {
        let path = crates.join(format!("src/shaders/{name}.wgsl"));
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    });
    let translated = translate(&files.concat());
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders.metal");
    if std::env::var_os("ARATU_WRITE_SHADERS").is_some() {
        fs::write(&file, &translated).expect("a writable file");
    }
    let committed = fs::read_to_string(&file).unwrap_or_default();
    assert!(
        committed == translated,
        "the shaders changed: `ARATU_WRITE_SHADERS=1 cargo test -p aratu-metal --test shaders` \
         writes src/shaders.metal"
    );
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
