//! Runs the form in a window, by hand or typing by itself for a number of frames.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::Config;
use aratu_ui::signal;
use form::{BACKGROUND, DARK_BACKGROUND, screen};

const USAGE: &str = "\
usage: form [options]

  --auto           write the message field without input, a character a frame
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

/// What `--auto` types, over and over.
const TYPED: &str = "The crab scuttles sideways across the mangrove roots at low tide. ";

struct Args {
    auto: bool,
    frames: Option<u64>,
    json: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        auto: false,
        frames: None,
        json: false,
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--auto" => parsed.auto = true,
            "--json" => parsed.json = true,
            "--frames" => {
                let value = args.next().ok_or("--frames needs a value")?;
                let frames = value
                    .parse()
                    .map_err(|_| format!("--frames expects a number, got {value:?}"))?;
                parsed.frames = Some(frames);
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
                eprintln!("form: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = Config {
        title: "Aratu: form".into(),
        size: (420.0, 640.0),
        background: BACKGROUND,
        dark_background: Some(DARK_BACKGROUND),
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        ..Config::default()
    };
    let message = signal(String::new());
    let auto = args.auto;
    let mut typed = TYPED.chars().cycle();
    let typing = move |_| {
        if auto {
            let next = typed.next().unwrap_or(' ');
            message.update(|text| {
                if text.len() >= TYPED.len() / 2 {
                    text.clear();
                }
                text.push(next);
            });
        }
        auto
    };
    match aratu_ui::run_with(config, move || screen(message), typing) {
        Ok(report) => {
            if args.frames.is_some() {
                if args.json {
                    println!("{}", report.to_json());
                } else {
                    println!("{report}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("form: {error}");
            ExitCode::FAILURE
        }
    }
}
