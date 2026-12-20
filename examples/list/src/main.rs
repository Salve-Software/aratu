//! A list of rows with text: scrolling moves one layer, and only the rows near the view exist.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Backend, Config};
use aratu_ui::{Element, Insets, Rgba, Signal, column, list, row, safe_area, scroll, signal, text};

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const PANEL: Rgba = Rgba::hex(0x1e293b);
const PICKED: Rgba = Rgba::hex(0x334155);
const INK: Rgba = Rgba::hex(0xe2e8f0);
const MUTED: Rgba = Rgba::hex(0x94a3b8);
const ACCENTS: [Rgba; 4] = [
    Rgba::hex(0x22d3ee),
    Rgba::hex(0x4ade80),
    Rgba::hex(0xfbbf24),
    Rgba::hex(0xf472b6),
];
const NOTES: [&str; 4] = [
    "Moves with one offset",
    "Laid out once, at mount",
    "Cut by the box it scrolls in",
    "Tapped where it is now",
];

const ROW_HEIGHT: f32 = 64.0;

const USAGE: &str = "\
usage: list [options]

  --count N        rows in the list (default 10000)
  --all            mount every row instead of the ones near the view
  --auto           scroll without input, down and back up
  --speed N        with --auto, points scrolled per frame (default 12)
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   wgpu, metal, surface, layers or adaptive (the default on macOS)";

struct Args {
    count: usize,
    all: bool,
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
                "--all" => parsed.all = true,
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

fn item(index: Signal<usize>) -> Element {
    let picked = signal(false);
    row()
        .height(ROW_HEIGHT)
        .padding(12.0)
        .gap(12.0)
        .radius(12.0)
        .background(move || if picked.get() { PICKED } else { PANEL })
        .on_tap(move || picked.update(|picked| *picked = !*picked))
        .child(
            row()
                .size(40.0, 40.0)
                .radius(20.0)
                .background(move || ACCENTS[index.get() % ACCENTS.len()]),
        )
        .child(
            column()
                .gap(2.0)
                .child(
                    text(move || format!("Row {}", index.get() + 1))
                        .font_size(16.0)
                        .color(INK),
                )
                .child(
                    text(move || NOTES[index.get() % NOTES.len()].to_owned())
                        .font_size(13.0)
                        .color(MUTED),
                ),
        )
}

fn screen(count: usize, all: bool, position: Signal<f64>) -> Element {
    let around = |safe: Insets| safe + Insets::all(16.0);
    let rows = match all {
        true => scroll().children((0..count).map(|index| item(signal(index)))),
        false => list(count, ROW_HEIGHT, item),
    };
    column()
        .fill()
        .background(BACKGROUND)
        .child(
            column()
                .padding_edges(move || {
                    around(Insets {
                        bottom: 0.0,
                        ..safe_area()
                    })
                })
                .gap(2.0)
                .child(text("Aratu").font_size(22.0).color(INK))
                .child(text(format!("{count} rows")).font_size(14.0).color(MUTED)),
        )
        .child(
            rows.position(position)
                .padding_edges(move || {
                    around(Insets {
                        top: 0.0,
                        ..safe_area()
                    })
                })
                .gap(8.0),
        )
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

    match aratu_ui::run_with(config, move || screen(count, all, position), scrolling) {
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
