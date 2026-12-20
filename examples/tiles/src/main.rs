//! Uma tela feita de elementos: tocar num ladrilho repinta só aquele ladrilho.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Backend, Config};
use aratu_ui::{Element, Rgba, Signal, batch, column, memo, row, signal};

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const PANEL: Rgba = Rgba::hex(0x1e293b);
const DIM: Rgba = Rgba::hex(0x334155);
const LIT: Rgba = Rgba::hex(0x22d3ee);
const DONE: Rgba = Rgba::hex(0x4ade80);
const TILE: f32 = 44.0;

const USAGE: &str = "\
usage: tiles [options]

  --count N        tiles on the screen (default 180)
  --auto           flip tiles without input
  --churn N        with --auto, tiles flipped per frame (default 8)
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   wgpu or metal (default: metal on Apple platforms)";

struct Args {
    count: usize,
    auto: bool,
    churn: usize,
    frames: Option<u64>,
    json: bool,
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            count: 180,
            auto: false,
            churn: 8,
            frames: None,
            json: false,
            backend: Backend::Auto,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--count" => parsed.count = number(&flag, &value()?)?,
                "--churn" => parsed.churn = number(&flag, &value()?)?,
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
        _ => Err(format!("--backend expects wgpu or metal, got {name:?}")),
    }
}

fn tile(on: Signal<bool>) -> Element {
    row()
        .size(TILE, TILE)
        .radius(10.0)
        .background(move || if on.get() { LIT } else { DIM })
        .on_tap(move || on.update(|lit| *lit = !*lit))
}

fn screen(tiles: Vec<Signal<bool>>) -> Element {
    let all_lit = {
        let tiles = tiles.clone();
        memo(move || tiles.iter().all(|tile| tile.get()))
    };
    column()
        .fill()
        .padding(16.0)
        .gap(12.0)
        .background(BACKGROUND)
        .child(row().height(56.0).radius(14.0).background(PANEL))
        .child(
            row()
                .height(10.0)
                .radius(5.0)
                .background(move || if all_lit.get() { DONE } else { PANEL }),
        )
        .child(row().wrap().gap(8.0).children(tiles.into_iter().map(tile)))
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
                eprintln!("tiles: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let config = Config {
        title: format!("Aratu: {} tiles", args.count),
        size: (432.0, 900.0),
        background: BACKGROUND,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        backend: args.backend,
    };

    let tiles: Vec<Signal<bool>> = (0..args.count).map(|_| signal(false)).collect();
    let flipped = tiles.clone();
    let (auto, churn) = (args.auto, args.churn);
    let mut cursor = 0usize;
    let flip_some = move |_| {
        if !auto || flipped.is_empty() {
            return false;
        }
        batch(|| {
            for _ in 0..churn {
                cursor = (cursor * 1_103_515_245 + 12_345) % 2_147_483_648;
                flipped[cursor % flipped.len()].update(|lit| *lit = !*lit);
            }
        });
        true
    };

    match aratu_ui::run_with(config, move || screen(tiles), flip_some) {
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
            eprintln!("tiles: {error}");
            ExitCode::FAILURE
        }
    }
}
