//! Runs the inbox in a window, by hand or opening and closing messages by itself.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use aratu_shell::Config;
use aratu_ui::{Signal, Stack, after, fling, signal};
use mail::{BACKGROUND, MESSAGES, Nav, Screen, app};

const USAGE: &str = "\
usage: mail [options]

  --auto           open a message and go back, over and over, without input
  --fling N        with --auto, throw the inbox at N points a second instead, down and back up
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

/// Throws the inbox at a speed, and back four seconds later, over and over.
fn throw(scrolled: Signal<f64>, speed: f32) {
    fling(scrolled, speed);
    after(Duration::from_secs(4), move || throw(scrolled, -speed));
}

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
    match args.fling {
        Some(speed) if args.auto => {
            after(Duration::from_millis(500), move || throw(scrolled, speed));
        }
        _ if args.auto => page(nav, 0),
        _ => {}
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
