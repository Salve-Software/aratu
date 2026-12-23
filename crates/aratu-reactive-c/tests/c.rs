//! Compiles a program in C and one in C++ against the header, and runs them.

use std::path::{Path, PathBuf};
use std::process::Command;

fn library() -> PathBuf {
    let test = std::env::current_exe().expect("this test");
    let directory = test.parent().expect("its directory");
    let files = std::fs::read_dir(directory).expect("the built files");
    let is_library = |file: &PathBuf| {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        name.starts_with("libaratu_reactive_c") && file.extension() == Some("a".as_ref())
    };
    let mut files = files.flatten().map(|file| file.path());
    files.find(is_library).expect("the static library")
}

fn run(compiler: &str, standard: &str, source: &str) {
    let crate_directory = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join(source.replace('.', "-"));
    let mut compile = Command::new(compiler);
    compile.args([standard, "-Wall", "-Wextra", "-Werror", "-UNDEBUG", "-o"]);
    compile
        .arg(&program)
        .arg("-I")
        .arg(crate_directory.join("include"));
    compile
        .arg(crate_directory.join("tests").join(source))
        .arg(library());
    if cfg!(target_os = "linux") {
        compile.args(["-lpthread", "-ldl", "-lm"]);
    }
    let compiled = compile.output().expect("a compiler");
    let errors = String::from_utf8_lossy(&compiled.stderr);
    assert!(compiled.status.success(), "{errors}");
    let ran = Command::new(program).output().expect("the program");
    let failure = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "ok\n", "{failure}");
}

#[test]
fn a_program_in_c_is_called_only_for_what_changed() {
    run("cc", "-std=c11", "cart.c");
}

#[test]
fn a_program_in_cpp_can_keep_its_own_values_and_closures() {
    run("c++", "-std=c++17", "greeting.cpp");
}
