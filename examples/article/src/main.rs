//! A long article, scrolled by itself for benchmarks or by wheel and touch.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use aratu_shell::{Backend, Config};
use aratu_ui::{Signal, after, fling, signal};
use article::{BACKGROUND, all, article, draft};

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

/// What is written with `--edit`, over and over, before the rest of the text.
const WRITTEN: &str = "At noon the mud is warm and nothing moves. ";

struct Args {
    count: usize,
    whole: bool,
    edit: bool,
    auto: bool,
    speed: f32,
    fling: Option<f32>,
    frames: Option<u64>,
    json: bool,
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            count: 200,
            whole: false,
            edit: false,
            auto: false,
            speed: 12.0,
            fling: None,
            frames: None,
            json: false,
            backend: Backend::Auto,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--count" => parsed.count = number(&flag, &value()?)?,
                "--speed" => parsed.speed = number(&flag, &value()?)?,
                "--fling" => parsed.fling = Some(number(&flag, &value()?)?),
                "--whole" => parsed.whole = true,
                "--edit" => parsed.edit = true,
                "--frames" => parsed.frames = Some(number(&flag, &value()?)?),
                "--backend" => parsed.backend = backend(&value()?)?,
                "--auto" => parsed.auto = true,
                "--json" => parsed.json = true,
                "--help" | "-h" => return Err(String::new()),
                _ => return Err(format!("unknown option {flag}")),
            }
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

/// Throws the article at a speed, and back once it came to rest, over and over.
fn throw(position: Signal<f64>, speed: f32) {
    fling(position, speed);
    after(Duration::from_secs(4), move || throw(position, -speed));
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
        title: format!("Aratu: {} paragraphs", args.count),
        size: (432.0, 900.0),
        background: BACKGROUND,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        backend: args.backend,
    };

    let position = signal(0.0_f64);
    let (count, whole, thrown) = (args.count, args.whole, args.fling.filter(|_| args.auto));
    let content = args.edit.then(|| signal(all(count)));
    let auto = args.auto && thrown.is_none();
    let mut step = f64::from(args.speed);
    let mut before = f64::NAN;
    let mut written = 0;
    let scrolling = move |_| {
        if !auto {
            return false;
        }
        if let Some(content) = content {
            let next = written % WRITTEN.len();
            content.update(|text| text.insert_str(written, &WRITTEN[next..=next]));
            written += 1;
            return true;
        }
        let now = position.get();
        if now == before {
            step = -step;
        }
        before = now;
        position.set(now + step);
        true
    };

    let root = move || {
        if let Some(speed) = thrown {
            after(Duration::from_millis(500), move || throw(position, speed));
        }
        match content {
            Some(content) => draft(content, position),
            None => article(count, whole, position),
        }
    };
    match aratu_ui::run_with(config, root, scrolling) {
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
            eprintln!("article: {error}");
            ExitCode::FAILURE
        }
    }
}
