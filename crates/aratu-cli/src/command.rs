//! Runs the programs of the platforms.

use std::ffi::OsStr;
use std::io::{self, ErrorKind, Read};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};

const BETWEEN_LOOKS: Duration = Duration::from_millis(20);

pub(crate) fn run(command: &mut Command) -> Result<String> {
    let program = command.get_program().to_owned();
    let output = command
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => anyhow!("`{}` was not found", name_of(&program)),
            _ => error.into(),
        })
        .with_context(|| format!("cannot run `{}`", name_of(&program)))?;
    let Output {
        status,
        stdout,
        stderr,
    } = output;
    let stdout = String::from_utf8_lossy(&stdout).into_owned();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr);
        let reason = [stderr.trim(), stdout.trim()].join("\n");
        bail!("`{}` failed: {}", name_of(&program), reason.trim());
    }
    Ok(stdout)
}

// Returns what it printed, also if it is ended because `how_far` it is has not changed for so long.
pub(crate) fn run_while_it_gets_on(
    command: &mut Command,
    patience: Duration,
    how_far: impl Fn() -> u64,
) -> io::Result<String> {
    let (command, printed) = (command.stdin(Stdio::null()), Stdio::piped());
    let mut program = command.stdout(printed).stderr(Stdio::null()).spawn()?;
    let mut output = program.stdout.take().ok_or(ErrorKind::BrokenPipe)?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = output.read_to_end(&mut bytes);
        bytes
    });
    let (mut far, mut since) = (how_far(), Instant::now());
    while program.try_wait()?.is_none() {
        thread::sleep(BETWEEN_LOOKS);
        let now = how_far();
        if now != far {
            (far, since) = (now, Instant::now());
        } else if since.elapsed() > patience {
            program.kill()?;
            program.wait()?;
            break;
        }
    }
    let bytes = reader.join().unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn name_of(program: &OsStr) -> String {
    let path = std::path::Path::new(program);
    let name = path.file_name().unwrap_or(program);
    name.to_string_lossy().into_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn shell(line: &str) -> Command {
        let mut shell = Command::new("sh");
        shell.args(["-c", line]);
        shell
    }

    #[test]
    fn a_program_that_stands_still_is_ended_and_one_that_gets_on_is_not() {
        let patience = Duration::from_millis(300);
        let began = Instant::now();
        let told = run_while_it_gets_on(&mut shell("echo first; exec sleep 60"), patience, || 0);
        assert_eq!(told.expect("a shell"), "first\n");
        assert!(began.elapsed() < Duration::from_secs(20));

        let looks = Cell::new(0);
        let gets_on = || {
            looks.set(looks.get() + 1);
            looks.get()
        };
        let told = run_while_it_gets_on(&mut shell("sleep 1; echo last"), patience, gets_on);
        assert_eq!(told.expect("a shell"), "last\n");
    }
}
