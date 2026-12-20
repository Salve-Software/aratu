//! Command line for the rows benchmark.

use aratu_shell::Backend;
use std::process::ExitCode;

const USAGE: &str = "\
usage: rows [options]

  --auto           run the scripted sequence (default)
  --frames N       report shell statistics for N frames instead of edit times
  --rows N         rows created at a time (default 1000)
  --rounds N       times the seven operations run (default 5)
  --backend NAME   wgpu, metal, surface, layers or adaptive (the default on macOS)";

#[derive(Debug)]
struct Args {
    rows: u32,
    rounds: u64,
    frames: Option<u64>,
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            rows: 1_000,
            rounds: 5,
            frames: None,
            backend: Backend::Auto,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--auto" => {}
                "--frames" => parsed.frames = Some(number(&flag, &value()?)?),
                "--rows" => parsed.rows = number(&flag, &value()?)?,
                "--rounds" => parsed.rounds = number(&flag, &value()?)?,
                "--backend" => parsed.backend = backend(&value()?)?,
                "--help" | "-h" => return Err(String::new()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        if parsed.rows == 0 || parsed.rounds == 0 || parsed.frames == Some(0) {
            return Err("counts must be positive".into());
        }
        if parsed.rounds > u64::from(u32::MAX / parsed.rows / 3) {
            return Err("too many rows for unique ids".into());
        }
        Ok(parsed)
    }
}

fn number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{flag} expects a number, got {text:?}"))
}

fn backend(name: &str) -> Result<Backend, String> {
    match name {
        "wgpu" => Ok(Backend::Wgpu),
        "metal" => Ok(Backend::Metal),
        "surface" => Ok(Backend::Surface),
        "layers" => Ok(Backend::Layers),
        "adaptive" => Ok(Backend::Adaptive),
        _ => Err(format!(
            "--backend expects wgpu, metal, surface, layers or adaptive, got {name:?}"
        )),
    }
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("rows: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    rows::run(args.rows, args.rounds, args.frames, args.backend)
}
