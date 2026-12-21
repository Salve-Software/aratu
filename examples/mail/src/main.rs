//! Runs the inbox in a window, by hand or opening and closing messages by itself.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::Config;
use aratu_ui::{Stack, signal};
use mail::{BACKGROUND, Screen, Script, app};

const USAGE: &str = "\
usage: mail [options]

  --auto           open a message and go back, over and over, without input
  --fling N        with --auto, throw the inbox at N points a second instead, down and back up
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

struct Args {
    auto: bool,
    fling: Option<f32>,
    frames: Option<u64>,
    json: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        auto: false,
        fling: None,
        frames: None,
        json: false,
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--auto" => parsed.auto = true,
            "--json" => parsed.json = true,
            "--frames" => parsed.frames = Some(number(&flag, args.next())?),
            "--fling" => parsed.fling = Some(number(&flag, args.next())?),
            "--help" | "-h" => return Err(String::new()),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(parsed)
}

fn number<T: std::str::FromStr>(flag: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{flag} needs a value"))?;
    let number = value.parse();
    number.map_err(|_| format!("{flag} expects a number, got {value:?}"))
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
                eprintln!("mail: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = Config {
        title: "Aratu: mail".into(),
        size: (420.0, 800.0),
        background: BACKGROUND,
        max_frames: args.frames,
        on_first_frame: args.auto.then_some(announce_first_frame as fn()),
        ..Config::default()
    };
    let nav = Stack::new(Screen::Inbox);
    let scrolled = signal(0.0);
    if args.auto {
        let script = args.fling.map_or(Script::Pages, Script::Fling);
        script.start(nav, scrolled);
    }
    match aratu_ui::run(config, move || app(nav, scrolled)) {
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
            eprintln!("mail: {error}");
            ExitCode::FAILURE
        }
    }
}
