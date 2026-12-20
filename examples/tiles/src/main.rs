//! A screen built from elements: tapping a tile repaints only that tile.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::{Backend, Config};
use aratu_ui::{Element, Insets, Rgba, Signal, batch, column, memo, row, safe_area, signal, text};

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const PANEL: Rgba = Rgba::hex(0x1e293b);
const DIM: Rgba = Rgba::hex(0x334155);
const LIT: Rgba = Rgba::hex(0x22d3ee);
const DONE: Rgba = Rgba::hex(0x4ade80);
const INK: Rgba = Rgba::hex(0xe2e8f0);
const MUTED: Rgba = Rgba::hex(0x94a3b8);
const TILE: f32 = 44.0;

const USAGE: &str = "\
usage: tiles [options]

  --count N        tiles on the screen (default 180)
  --auto           flip tiles without input
  --churn N        with --auto, tiles flipped per frame (default 8)
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON
  --backend NAME   wgpu, metal, surface, layers or adaptive (the default on macOS)
  --screenshot P   render one frame offscreen to a PNG and exit (Apple only)";

struct Args {
    count: usize,
    auto: bool,
    churn: usize,
    frames: Option<u64>,
    json: bool,
    backend: Backend,
    screenshot: Option<std::path::PathBuf>,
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
            screenshot: None,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--count" => parsed.count = number(&flag, &value()?)?,
                "--churn" => parsed.churn = number(&flag, &value()?)?,
                "--frames" => parsed.frames = Some(number(&flag, &value()?)?),
                "--backend" => parsed.backend = backend(&value()?)?,
                "--screenshot" => parsed.screenshot = Some(value()?.into()),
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

fn tile(on: Signal<bool>) -> Element {
    row()
        .size(TILE, TILE)
        .radius(10.0)
        .background(move || if on.get() { LIT } else { DIM })
        .on_tap(move || on.update(|lit| *lit = !*lit))
}

fn screen(tiles: Vec<Signal<bool>>) -> Element {
    let lit = {
        let tiles = tiles.clone();
        memo(move || tiles.iter().filter(|tile| tile.get()).count())
    };
    let total = tiles.len();
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .gap(12.0)
        .background(BACKGROUND)
        .child(
            column()
                .padding(14.0)
                .gap(2.0)
                .radius(14.0)
                .background(PANEL)
                .child(text("Aratu").font_size(22.0).color(INK))
                .child(
                    text(move || format!("{} of {total} lit", lit.get()))
                        .font_size(14.0)
                        .color(MUTED),
                ),
        )
        .child(
            row()
                .height(10.0)
                .radius(5.0)
                .background(move || if lit.get() == total { DONE } else { PANEL }),
        )
        .child(row().wrap().gap(8.0).children(tiles.into_iter().map(tile)))
}

#[cfg(target_vendor = "apple")]
fn screenshot(path: &std::path::Path, root: Element) -> Result<(), Box<dyn std::error::Error>> {
    use aratu_metal::{Gpu, Offscreen, QuadRenderer};
    use aratu_render::Viewport;

    let (width, height, scale) = (432.0, 900.0, 2.0);
    let viewport = Viewport {
        width: (width * scale) as u32,
        height: (height * scale) as u32,
        scale,
    };
    let mut scene = aratu_scene::Scene::new();
    aratu_ui::mount(&mut scene, root, width, height, scale);

    let gpu = Gpu::new()?;
    let mut renderer = QuadRenderer::new(&gpu, Offscreen::FORMAT)?;
    let target = Offscreen::new(&gpu, viewport.width, viewport.height)?;
    renderer.sync(&gpu, &mut scene, viewport)?;
    let (pixels, _) = target.shoot(&gpu, &renderer, BACKGROUND);

    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, viewport.width, viewport.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

#[cfg(not(target_vendor = "apple"))]
fn screenshot(_: &std::path::Path, _: Element) -> Result<(), Box<dyn std::error::Error>> {
    Err("--screenshot needs the Metal backend".into())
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
    if let Some(path) = &args.screenshot {
        for tile in tiles.iter().step_by(3) {
            tile.set(true);
        }
        return match screenshot(path, screen(tiles)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("tiles: {error}");
                ExitCode::FAILURE
            }
        };
    }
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
