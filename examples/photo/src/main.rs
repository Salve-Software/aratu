//! Shows the chart, or a photo, in a window, to enlarge by hand or by itself for a number of frames.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use aratu_shell::{Config, Tick};
use aratu_ui::{ImageSource, signal};
use photo::{BACKGROUND, chart, screen};

const USAGE: &str = "\
usage: photo [options]

  --file PATH      show the photo at PATH in place of the chart; again for a page more
  --auto           enlarge it and back without input, on every frame
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

#[derive(Default)]
struct Args {
    files: Vec<PathBuf>,
    auto: bool,
    frames: Option<u64>,
    json: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--auto" => parsed.auto = true,
            "--file" => parsed
                .files
                .push(args.next().ok_or("--file needs a path")?.into()),
            "--json" => parsed.json = true,
            "--frames" => {
                let value = args.next().ok_or("--frames needs a value")?;
                let frames = value.parse();
                parsed.frames =
                    Some(frames.map_err(|_| format!("--frames expects a number, got {value:?}"))?);
            }
            "--help" | "-h" => return Err(String::new()),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(parsed)
}

fn announce_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("photo: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = Config {
        title: "Aratu: photo".into(),
        size: (420.0, 760.0),
        background: BACKGROUND,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        ..Config::default()
    };
    let larger = args.auto.then(|| signal(1.0));
    let enlarging = move |tick: Tick| {
        if let Some(larger) = larger {
            larger.set(2.5 - 1.5 * (tick.time.as_secs_f32() * 2.0).cos());
        }
        larger.is_some()
    };
    let pictures = match args.files.is_empty() {
        true => vec![chart().into()],
        false => args.files.into_iter().map(ImageSource::File).collect(),
    };
    match aratu_ui::run_with(config, move || screen(pictures, larger), enlarging) {
        Ok(report) => {
            if args.frames.is_some() {
                match args.json {
                    true => println!("{}", report.to_json()),
                    false => println!("{report}"),
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("photo: {error}");
            ExitCode::FAILURE
        }
    }
}
