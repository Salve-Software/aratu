//! Runs the inbox in a window, by hand or opening and closing messages by itself.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use aratu_shell::Config;
use aratu_ui::{Stack, after};
use mail::{BACKGROUND, MESSAGES, Nav, Screen, app};

const USAGE: &str = "\
usage: mail [options]

  --auto           open a message and go back, over and over, without input
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

/// How long `--auto` stays before it opens a message or goes back.
const PACE: Duration = Duration::from_millis(700);

/// Opens a message or goes back from one, again and again.
fn page(nav: Nav, turn: usize) {
    after(PACE, move || {
        if !nav.pop() {
            nav.push(Screen::Message(turn % MESSAGES));
        }
        page(nav, turn + 1);
    });
}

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
    if args.auto {
        page(nav, 0);
    }
    match aratu_ui::run(config, move || app(nav)) {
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
