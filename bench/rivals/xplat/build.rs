//! Reads the words of the suite's texts from its own sources, which are not part of this repository.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=XPLAT_BENCHMARKS");
    let here = env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let cloned = Path::new(&here).join("../../build/rivals/xplat-benchmarks");
    let suite = env::var_os("XPLAT_BENCHMARKS").map_or(cloned, PathBuf::from);
    let source = suite.join("scenarios/src/text.ts");
    println!("cargo::rerun-if-changed={}", source.display());
    let words = fs::read_to_string(source).map_or_else(|_| Vec::new(), |text| words(&text));
    let out = env::var_os("OUT_DIR").expect("cargo sets it");
    let list = format!("&{words:?}");
    fs::write(Path::new(&out).join("words.rs"), list).expect("a writable OUT_DIR");
}

/// What is between quotes in the array that comes first in the file.
fn words(source: &str) -> Vec<String> {
    let array = source
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'));
    let array = array.map_or("", |(array, _)| array);
    let quoted = array.split('\'').skip(1).step_by(2);
    quoted.map(str::to_owned).collect()
}
