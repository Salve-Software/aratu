//! Makes a patch of all functions of a program. As its linker, it keeps what it is linked from.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs, io};

use aratu_patch::make::{Build, Entrances, make_of_all};

const LINKER: &str = "AS_DATA_LINKER";

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let done = match env::var_os(LINKER) {
        Some(linker) => link(&linker, &arguments),
        None => make(Path::new(&arguments[0])),
    };
    done.unwrap_or_else(|error| {
        eprintln!("{error}");
        ExitCode::FAILURE
    })
}

fn kept_for(program: &Path) -> PathBuf {
    program.with_added_extension("objects")
}

fn link(linker: &OsStr, arguments: &[OsString]) -> io::Result<ExitCode> {
    let status = Command::new(linker).args(arguments).status()?;
    let output = arguments
        .iter()
        .skip_while(|argument| *argument != "-o")
        .nth(1);
    let output = output
        .map(Path::new)
        .filter(|output| output.extension().is_none());
    if let Some(output) = output {
        let kept = kept_for(output);
        let _ = fs::remove_dir_all(&kept);
        fs::create_dir_all(&kept)?;
        let is_object = |file: &&Path| {
            let kinds = ["o", "a", "rlib"].map(OsStr::new);
            file.extension().is_some_and(|kind| kinds.contains(&kind))
        };
        let objects = arguments.iter().map(Path::new).filter(is_object);
        for (number, object) in objects.enumerate() {
            fs::copy(object, kept.join(format!("{number:03}")))?;
        }
    }
    let is_done = status.success();
    Ok(if is_done {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn make(program: &Path) -> io::Result<ExitCode> {
    let files = fs::read_dir(kept_for(program))?.map(|entry| Ok(entry?.path()));
    let mut files = files.collect::<io::Result<Vec<PathBuf>>>()?;
    files.sort();
    let objects = files.iter().map(fs::read).collect::<io::Result<Vec<_>>>()?;
    let content = fs::read(program)?;
    let build = Build {
        objects: objects.iter().map(Vec::as_slice).collect(),
        program: &content,
    };
    let entrances = Entrances {
        roots: &["_main", "main"],
        stay: &[],
    };
    let made = make_of_all(&build, entrances).map_err(io::Error::other)?;
    fs::write(program.with_added_extension("patch"), made.patch.to_bytes())?;
    println!(
        "{} of {} functions are data",
        made.functions.len(),
        made.all
    );
    Ok(ExitCode::SUCCESS)
}
