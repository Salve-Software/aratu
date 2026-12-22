//! A long article, scrolled by itself for benchmarks or by wheel and touch.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Backend, Config};
use article::{BACKGROUND, Options, number};

const USAGE: &str = "\
usage: article [options]

  --count N        paragraphs in the article (default 200, some 100 KB)
  --whole          all of them in one text
  --edit           all of them in a text to write in, and with --auto a character a frame
  --auto           scroll without input, down and back up
  --speed N        with --auto, points scrolled per frame (default 12)
  --fling N        with --auto, throw it at N points a second instead, down and back up
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   wgpu, metal, surface, layers or adaptive (the default on macOS)";

#[derive(Default)]
struct Args {
    options: Options,
    frames: Option<u64>,
    json: bool,
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        while let Some(flag) = args.next() {
            if parsed.options.take(&flag, || args.next())? {
                continue;
            }
            match flag.as_str() {
                "--frames" => parsed.frames = Some(number(&flag, args.next())?),
                "--backend" => parsed.backend = backend(&args.next().unwrap_or_default())?,
                "--json" => parsed.json = true,
                "--help" | "-h" => return Err(String::new()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        Ok(parsed)
    }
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

fn announce_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("article: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = Config {
        title: format!("Aratu: {} paragraphs", args.options.count),
        size: (432.0, 900.0),
        background: BACKGROUND,
        dark_background: None,
        largest_text: 2.0,
        max_frames: args.frames,
        on_first_frame: Some(announce_first_frame),
        backend: args.backend,
    };
    match args.options.run(config) {
        Ok(report) => {
            if args.frames.is_some() && args.json {
                println!("{}", report.to_json());
            } else if args.frames.is_some() {
                println!("{report}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("article: {error}");
            ExitCode::FAILURE
        }
    }
}
