//! Builds of the sample, each with what its linker got.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::{env, fs};

use object::{File, Object, ObjectSegment, ObjectSymbol};

use crate::make::{Build, FOR_LLVM};

const MAIN: &str = include_str!("sample/main.rs");
const PIER: &str = include_str!("sample/pier.rs");
const TARGET: &str = "ARATU_SAMPLE_TARGET";
const RUNNER: &str = "ARATU_SAMPLE_RUNNER";
const LINKER: &str = r#"#!/bin/sh
rm -rf "$KEPT" && mkdir -p "$KEPT"
for one in "$@"; do
    case "$one" in *.o | *.rlib | *.a) cp "$one" "$KEPT/" ;; esac
done
exec ${ARATU_SAMPLE_LINKER:-cc} "$@"
"#;

pub(super) struct Linked {
    pub(super) file: PathBuf,
    program: Vec<u8>,
    objects: Vec<Vec<u8>>,
}

pub(super) fn show() -> &'static str {
    if is_for_apple() { "_show" } else { "show" }
}

fn is_for_apple() -> bool {
    cfg!(target_vendor = "apple") && env::var_os(TARGET).is_none()
}

// A phone can run the sample instead of this computer.
pub(super) fn command_for(program: &Path) -> Command {
    let Some(runner) = env::var_os(RUNNER) else {
        return Command::new(program);
    };
    let mut command = Command::new(runner);
    command.arg(program);
    command
}

impl Linked {
    pub(super) fn build(&self) -> Build<'_> {
        Build {
            objects: self.objects.iter().map(Vec::as_slice).collect(),
            program: &self.program,
        }
    }

    pub(super) fn function_at(&self, place: u64) -> String {
        let program = File::parse(&*self.program).expect("a program");
        let code = program
            .segments()
            .find(|segment| segment.name() == Ok(Some("__TEXT")));
        let place = place + code.map_or(0, |code| code.address());
        let before = program.symbols().filter(|symbol| {
            symbol.is_definition() && symbol.address() <= place && symbol.name() != Ok("")
        });
        let symbol = before.max_by_key(ObjectSymbol::address);
        symbol
            .and_then(|symbol| Some(symbol.name().ok()?.to_owned()))
            .expect("the name of a function")
    }
}

// As it is in the store, with all that changes, with a text that changed, and with one more part that nobody names.
pub(super) fn builds() -> &'static [Linked; 4] {
    const LAST_PIER: &str = "static OTHER_PIER: u32 = 12;\n";
    static BUILDS: OnceLock<[Linked; 4]> = OnceLock::new();
    BUILDS.get_or_init(|| {
        let test = env::current_exe().expect("this test");
        let folder = test.parent().and_then(Path::parent);
        let folder = folder.expect("a folder of cargo").join("patch-sample");
        write_project(&folder);
        let with = |is_after: &str| [MAIN, PIER].map(|source| source.replace("is_after", is_after));
        let [main, pier] = with("any()");
        let with_a_text = main.replace("The harbor is closed", "The harbor opens at six");
        let end = main.find(LAST_PIER).expect("a pier") + LAST_PIER.len();
        let (until, after) = main.split_at(end);
        let start = until.rfind("#[used]").expect("where it begins");
        let another = until[start..].replace("OTHER_PIER", "THIRD_PIER");
        let with_a_pier = format!("{until}{another}{after}");
        [
            build(&folder, "store", &[main.clone(), pier.clone()]),
            build(&folder, "now", &with("all()")),
            build(&folder, "text", &[with_a_text, pier.clone()]),
            build(&folder, "third", &[with_a_pier, pier]),
        ]
    })
}

fn write_project(folder: &Path) {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = |name: &str, rest: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\n{rest}")
    };
    let of_main = format!(
        "[dependencies]\naratu-patch = {{ path = \"{}\" }}\npier = {{ path = \"pier\" }}\n\
         [workspace]\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\npanic = \"abort\"\n\
         [profile.release.package.pier]\nopt-level = \"z\"\n",
        own.display()
    );
    let linker = folder.join("linker.sh");
    let mut flags = vec![
        format!("llvm-args={}", FOR_LLVM[0]),
        "symbol-mangling-version=v0".into(),
    ];
    if !is_for_apple() {
        flags.push("link-arg=-Wl,--build-id".into());
    }
    let flags = flags.iter().map(|flag| format!("\"-C\", \"{flag}\""));
    let flags = flags.collect::<Vec<_>>().join(", ");
    let config = format!(
        "[target.'cfg(unix)']\nlinker = \"{}\"\nrustflags = [{flags}]\n",
        linker.display()
    );
    for (file, content) in [
        ("Cargo.toml", manifest("sample", &of_main)),
        ("pier/Cargo.toml", manifest("pier", "")),
        (".cargo/config.toml", config),
        ("linker.sh", LINKER.into()),
    ] {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(file, content).expect("a file");
    }
    let versions = own.join("../../Cargo.lock");
    fs::copy(versions, folder.join("Cargo.lock")).expect("the versions of all packages");
    let done = Command::new("chmod").arg("755").arg(&linker).status();
    assert!(done.is_ok_and(|status| status.success()));
}

fn build(folder: &Path, name: &str, [main, pier]: &[String; 2]) -> Linked {
    for (file, content) in [("src/main.rs", main), ("pier/src/lib.rs", pier)] {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(file, content).expect("a file");
    }
    let kept = folder.join(format!("{name}-objects"));
    let mut cargo = Command::new("cargo");
    cargo.args(["build", "--release", "--offline", "--quiet"]);
    let target = env::var(TARGET).ok();
    if let Some(target) = &target {
        cargo.args(["--target", target]);
    }
    let results = folder.join("target");
    let done = cargo
        .current_dir(folder)
        .env("CARGO_TARGET_DIR", &results)
        .env("KEPT", &kept)
        .output()
        .expect("cargo");
    let problem = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{problem}");
    let file = folder.join(name);
    let made = results.join(target.unwrap_or_default());
    fs::copy(made.join("release/sample"), &file).expect("a program");
    let objects = fs::read_dir(kept).expect("what was linked");
    let mut objects: Vec<_> = objects.flatten().map(|entry| entry.path()).collect();
    objects.sort();
    let read = |file: &PathBuf| fs::read(file).expect("a file of the build");
    Linked {
        program: read(&file),
        objects: objects.iter().map(read).collect(),
        file,
    }
}
