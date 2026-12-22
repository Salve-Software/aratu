//! A list of rows with text: scrolling moves one layer, and only the rows near the view exist.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Backend, Config};
use aratu_ui::signal;
use list::{BACKGROUND, measured_screen, screen, section_screen, variable_screen};

const USAGE: &str = "\
usage: list [options]

  --count N        rows in the list (default 10000)
  --all            mount every row instead of the ones near the view
  --sections       group twenty rows under each header with horizontal shortcuts
  --variation N    use indexed heights, adding N points to every second row
  --measure        measure heights as rows enter the window, including --variation
  --auto           scroll without input, down and back up
  --speed N        with --auto, points scrolled per frame (default 12)
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   wgpu, metal, surface, layers or adaptive (the default on macOS)";

struct Args {
    count: usize,
    all: bool,
    sections: bool,
    variation: Option<f32>,
    measure: bool,
    auto: bool,
    speed: f32,
    frames: Option<u64>,
    json: bool,
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            count: 10_000,
            all: false,
            sections: false,
            variation: None,
            measure: false,
            auto: false,
            speed: 12.0,
            frames: None,
            json: false,
            backend: Backend::Auto,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--count" => parsed.count = number(&flag, &value()?)?,
                "--speed" => parsed.speed = number(&flag, &value()?)?,
                "--frames" => parsed.frames = Some(number(&flag, &value()?)?),
                "--backend" => parsed.backend = backend(&value()?)?,
                "--variation" => parsed.variation = Some(number(&flag, &value()?)?),
                "--measure" => parsed.measure = true,
                "--sections" => parsed.sections = true,
                "--all" => parsed.all = true,
                "--auto" => parsed.auto = true,
                "--json" => parsed.json = true,
                "--help" | "-h" => return Err(String::new()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        if parsed.sections && (parsed.all || parsed.variation.is_some() || parsed.measure) {
            return Err(
                "--sections cannot be combined with --all, --variation or --measure".into(),
            );
        }
        if parsed.measure && parsed.all {
            return Err("--measure requires a virtualized list".into());
        }
        if let Some(extra) = parsed.variation {
            if !extra.is_finite() || extra < 0.0 {
                return Err("--variation expects a finite nonnegative height".into());
            }
            if parsed.all {
                return Err("--variation requires a virtualized list".into());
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

fn announce_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("list: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let config = Config {
        title: format!("Aratu: {} rows", args.count),
        size: (432.0, 900.0),
        background: BACKGROUND,
        dark_background: None,
        largest_text: 2.0,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        backend: args.backend,
    };

    let position = signal(0.0_f64);
    let (auto, count, all) = (args.auto, args.count, args.all);
    let mut step = f64::from(args.speed);
    let mut before = f64::NAN;
    let scrolling = move |_| {
        if !auto {
            return false;
        }
        let now = position.get();
        if now == before {
            step = -step;
        }
        before = now;
        position.set(now + step);
        true
    };

    let root = move || match args.variation {
        _ if args.sections => section_screen(count, position),
        extra if args.measure => measured_screen(count, extra.unwrap_or(0.0), position),
        Some(extra) => variable_screen(count, extra, position),
        None => screen(count, all, position),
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
            eprintln!("list: {error}");
            ExitCode::FAILURE
        }
    }
}
