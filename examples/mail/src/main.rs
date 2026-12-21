//! Runs the inbox in a window, by hand or opening and closing messages by itself.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Config, Tick};
use aratu_ui::Stack;
use mail::{BACKGROUND, MESSAGES, Screen, app};

const USAGE: &str = "\
usage: mail [options]

  --auto           open a message and go back, over and over, without input
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

/// Frames `--auto` leaves between opening a message and going back.
const PACE: u64 = 60;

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
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        ..Config::default()
    };
    let nav = Stack::new(Screen::Inbox);
    let auto = args.auto;
    let paging = move |tick: Tick| {
        if auto && tick.frame.is_multiple_of(PACE) && !nav.pop() {
            nav.push(Screen::Message(
                tick.frame as usize / PACE as usize % MESSAGES,
            ));
        }
        auto
    };
    match aratu_ui::run_with(config, move || app(nav), paging) {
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
