//! Makes a patch of all functions of a program, or of what one has that an older one has not. As their linker, it keeps
//! what they are linked from.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs, io};

use aratu_patch::make::{Build, Entrances, make, make_of_all};

const LINKER: &str = "AS_DATA_LINKER";

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let done = match env::var_os(LINKER) {
        Some(linker) => link(&linker, &arguments),
        None => write_patch(&arguments),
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

struct Kept {
    objects: Vec<Vec<u8>>,
    program: Vec<u8>,
}

impl Kept {
    fn of(program: &Path) -> io::Result<Self> {
        let files = fs::read_dir(kept_for(program))?.map(|entry| Ok(entry?.path()));
        let mut files = files.collect::<io::Result<Vec<PathBuf>>>()?;
        files.sort();
        Ok(Self {
            objects: files.iter().map(fs::read).collect::<io::Result<_>>()?,
            program: fs::read(program)?,
        })
    }

    fn build(&self) -> Build<'_> {
        Build {
            objects: self.objects.iter().map(Vec::as_slice).collect(),
            program: &self.program,
        }
    }
}

fn write_patch(programs: &[OsString]) -> io::Result<ExitCode> {
    let entrances = Entrances {
        roots: &["_main", "main"],
        ..Entrances::default()
    };
    let programs: Vec<&Path> = programs.iter().map(Path::new).collect();
    let made = match *programs {
        [program] => make_of_all(&Kept::of(program)?.build(), entrances),
        [older, program] => {
            let [older, now] = [Kept::of(older)?, Kept::of(program)?];
            make(&older.build(), &now.build(), entrances)
        }
        _ => {
            return Err(io::Error::other(
                "it takes a program, or an older one and a program",
            ));
        }
    };
    let made = made.map_err(io::Error::other)?;
    let last = programs[programs.len() - 1];
    fs::write(last.with_added_extension("patch"), made.patch.to_bytes())?;
    println!(
        "{} of {} functions are data, and {} of them changed",
        made.functions.len(),
        made.all,
        made.changed.len()
    );
    Ok(ExitCode::SUCCESS)
}
