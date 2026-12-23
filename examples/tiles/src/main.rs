//! A grid of tiles: tapping one repaints only that tile.

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use aratu::{
    Config, Element, Headless, Insets, Rgba, Signal, Tick, batch, column, memo, row, safe_area,
    signal, text,
};
use support::Arguments;

const USAGE: &str = "\
  --count N        tiles on the screen (default 180)
  --churn N        with --auto, tiles toggled per frame (default 8)
  --spin           with --auto, rotate and scale every tile in each frame instead
  --screenshot P   render one frame to a PNG file and exit";

const SIZE: (f32, f32) = (432.0, 900.0);
const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const PANEL_COLOR: Rgba = Rgba::hex(0x1e293b);
const OFF_COLOR: Rgba = Rgba::hex(0x334155);
const ON_COLOR: Rgba = Rgba::hex(0x22d3ee);
const COMPLETE_COLOR: Rgba = Rgba::hex(0x4ade80);
const TEXT_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const MUTED_COLOR: Rgba = Rgba::hex(0x94a3b8);
const TILE_SIZE: f32 = 44.0;

fn main() -> ExitCode {
    let mut arguments = Arguments::from_env();
    let count = arguments.option("--count").unwrap_or(180);
    let churn = arguments.option("--churn").unwrap_or(8);
    let is_spinning = arguments.flag("--spin");
    let screenshot_path: Option<PathBuf> = arguments.option("--screenshot");
    let options = arguments.finish(USAGE);

    let tiles: Vec<Signal<bool>> = (0..count).map(|_| signal(false)).collect();
    let clock = is_spinning.then(|| signal(1.0));
    let result: Result<(), Box<dyn Error>> = if let Some(path) = screenshot_path {
        for tile in tiles.iter().step_by(3) {
            tile.set(true);
        }
        let mut app = Headless::new(SIZE.0, SIZE.1, 2.0, || screen(tiles, clock));
        app.set_background(BACKGROUND);
        app.save_picture(path).map_err(Into::into)
    } else {
        let config = Config {
            title: format!("Aratu: {count} tiles"),
            size: SIZE,
            background: BACKGROUND,
            ..Config::default()
        };
        let on_frame: Box<dyn FnMut(Tick) -> bool> = match clock {
            _ if !options.auto => Box::new(|_| false),
            Some(clock) => Box::new(move |tick| {
                clock.set(tick.time.as_secs_f32());
                true
            }),
            None => Box::new(toggle_repeatedly(tiles.clone(), churn)),
        };
        let clock = clock.filter(|_| options.auto);
        let run = options.run_with(config, move || screen(tiles, clock), on_frame);
        run.map_err(Into::into)
    };
    if let Err(error) = result {
        eprintln!("tiles: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn toggle_repeatedly(tiles: Vec<Signal<bool>>, churn: usize) -> impl FnMut(Tick) -> bool {
    let mut random = 0_usize;
    move |_| {
        if tiles.is_empty() {
            return false;
        }
        batch(|| {
            for _ in 0..churn {
                random = (random * 1_103_515_245 + 12_345) % 2_147_483_648;
                tiles[random % tiles.len()].update(|is_on| *is_on = !*is_on);
            }
        });
        true
    }
}

fn tile(is_on: Signal<bool>, index: usize, clock: Option<Signal<f32>>) -> Element {
    let tile = row()
        .size(TILE_SIZE, TILE_SIZE)
        .radius(10.0)
        .background(move || if is_on.get() { ON_COLOR } else { OFF_COLOR })
        .on_tap(move || is_on.update(|is_on| *is_on = !*is_on));
    let Some(clock) = clock else { return tile };
    let phase = index as f32;
    tile.rotation(move || clock.get() * 1.5 + phase * 0.07)
        .scale(move || 0.85 + 0.15 * (clock.get() * 2.0 + phase * 0.13).sin())
}

fn screen(tiles: Vec<Signal<bool>>, clock: Option<Signal<f32>>) -> Element {
    let total = tiles.len();
    let counted = tiles.clone();
    let lit = memo(move || counted.iter().filter(|is_on| is_on.get()).count());
    let title = text("Aratu").font_size(22.0).color(TEXT_COLOR);
    let summary = text(move || format!("{} of {total} lit", lit.get()))
        .font_size(14.0)
        .color(MUTED_COLOR);
    let header = column()
        .padding(14.0)
        .gap(2.0)
        .radius(14.0)
        .background(PANEL_COLOR)
        .child(title)
        .child(summary);
    let status = row().height(10.0).radius(5.0).background(move || {
        if lit.get() == total {
            COMPLETE_COLOR
        } else {
            PANEL_COLOR
        }
    });
    let grid = row().wrap().gap(8.0).children(
        tiles
            .into_iter()
            .enumerate()
            .map(move |(index, is_on)| tile(is_on, index, clock)),
    );
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .gap(12.0)
        .background(BACKGROUND)
        .child(header)
        .child(status)
        .child(grid)
}
