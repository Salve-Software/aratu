//! A list of rows with text: scrolling moves one layer, and only the rows near the view exist.

mod sections;

pub use sections::section_screen;

use aratu_ui::{
    Element, Insets, Rgba, Signal, column, list, measured_list, row, safe_area, scroll, signal,
    text, variable_list,
};

pub const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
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

/// The screen: a header and `count` rows, virtualized unless `all` asks for every one mounted.
pub fn screen(count: usize, all: bool, position: Signal<f64>) -> Element {
    let rows = match all {
        true => scroll().children((0..count).map(|index| item(signal(index)))),
        false => list(count, ROW_HEIGHT, item),
    };
    frame(count, position, rows)
}

/// The same content with an indexed height per row and extra space on odd indices.
pub fn variable_screen(count: usize, extra: f32, position: Signal<f64>) -> Element {
    let heights = (0..count)
        .map(|index| row_height(index, extra))
        .collect::<Vec<_>>();
    frame(count, position, variable_list(heights, item))
}

pub fn measured_screen(count: usize, extra: f32, position: Signal<f64>) -> Element {
    let rows = measured_list(count, ROW_HEIGHT + extra / 2.0, move |index| {
        item(index).height(move || row_height(index.get(), extra))
    });
    frame(count, position, rows)
}

fn row_height(index: usize, extra: f32) -> f32 {
    if index.is_multiple_of(2) {
        ROW_HEIGHT
    } else {
        ROW_HEIGHT + extra
    }
}

fn frame(count: usize, position: Signal<f64>, rows: Element) -> Element {
    let around = |safe: Insets| safe + Insets::all(16.0);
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

/// The entry point the `NativeActivity` glue calls, on a thread of its own.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(activity: aratu_shell::AndroidApp) {
    aratu_shell::set_activity(activity);
    let config = aratu_shell::Config {
        background: BACKGROUND,
        ..aratu_shell::Config::default()
    };
    let position = signal(0.0_f64);
    let words = option_env!("ARATU_SCRIPT").unwrap_or_default();
    let sections = words.split_whitespace().any(|word| word == "sections");
    let shown = move || match sections {
        true => section_screen(10_000, position),
        false => screen(10_000, false, position),
    };
    if let Err(error) = aratu_ui::run(config, shown) {
        eprintln!("list: {error}");
    }
}
