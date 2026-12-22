//! Reads the words of the texts from the sources of the suite, which are not in this repository.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=XPLAT_BENCHMARKS");
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let default_clone = Path::new(&manifest_dir).join("../../build/rivals/xplat-benchmarks");
    let suite = env::var_os("XPLAT_BENCHMARKS").map_or(default_clone, PathBuf::from);
    let source = suite.join("scenarios/src/text.ts");
    println!("cargo::rerun-if-changed={}", source.display());
    let words = fs::read_to_string(source).map_or_else(|_| Vec::new(), |text| words(&text));
    let out = env::var_os("OUT_DIR").expect("cargo sets it");
    let list = format!("&{words:?}");
    fs::write(Path::new(&out).join("words.rs"), list).expect("a writable OUT_DIR");
}

fn words(source: &str) -> Vec<String> {
    let array = source
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'));
    let array = array.map_or("", |(array, _)| array);
    let quoted = array.split('\'').skip(1).step_by(2);
    quoted.map(str::to_owned).collect()
}
