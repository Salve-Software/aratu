//! Virtualized lists: with fixed, variable or measured row heights, and with sections.

mod sections;

use aratu_ui::{
    Config, Element, Error, Insets, Rgba, Signal, Tick, column, list, measured_list, row,
    safe_area, scroll, signal, text, variable_list,
};
use support::{Arguments, fail, script};

const USAGE: &str = "\
  --count N        rows in the list (default 10000)
  --all            mount every row, instead of the ones near the viewport
  --sections       group the rows under headers, with horizontal shortcuts
  --variation N    make every second row N points taller
  --measure        measure the rows as they mount, instead of giving their heights
  --speed N        with --auto, points scrolled per frame (default 12)";

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const ROW_COLOR: Rgba = Rgba::hex(0x1e293b);
const SELECTED_COLOR: Rgba = Rgba::hex(0x334155);
const TEXT_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const MUTED_COLOR: Rgba = Rgba::hex(0x94a3b8);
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

#[derive(Clone, Copy)]
enum Kind {
    Mounted,
    Fixed,
    Variable { extra: f32 },
    Measured { extra: f32 },
    Sections,
}

impl Kind {
    fn from_arguments(arguments: &mut Arguments) -> Self {
        let is_mounted = arguments.flag("--all");
        let has_sections = arguments.flag("--sections");
        let is_measured = arguments.flag("--measure");
        let extra: Option<f32> = arguments.option("--variation");
        if extra.is_some_and(|extra| !extra.is_finite() || extra < 0.0) {
            fail("--variation needs a finite height, of 0 or more");
        }
        match (is_mounted, has_sections, is_measured, extra) {
            (false, false, false, None) => Self::Fixed,
            (false, false, false, Some(extra)) => Self::Variable { extra },
            (false, false, true, extra) => Self::Measured {
                extra: extra.unwrap_or(0.0),
            },
            (true, false, false, None) => Self::Mounted,
            (false, true, false, None) => Self::Sections,
            _ => fail("--all and --sections cannot be combined with other kinds of list"),
        }
    }
}

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(10_000);
    let speed = arguments.option("--speed").unwrap_or(12.0);
    let kind = Kind::from_arguments(&mut arguments);
    let options = arguments.finish(USAGE);

    let position = signal(0.0);
    let on_frame: Box<dyn FnMut(Tick) -> bool> = if options.auto {
        Box::new(script::scroll(position, speed))
    } else {
        Box::new(|_| false)
    };
    let config = Config {
        title: format!("Aratu: {count} rows"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        ..Config::default()
    };
    options.run_with(config, move || screen(kind, count, position), on_frame)
}

fn item(index: Signal<usize>) -> Element {
    let is_selected = signal(false);
    let dot = row()
        .size(40.0, 40.0)
        .radius(20.0)
        .background(move || ACCENTS[index.get() % ACCENTS.len()]);
    let title = text(move || format!("Row {}", index.get() + 1))
        .font_size(16.0)
        .color(TEXT_COLOR);
    let note = text(move || NOTES[index.get() % NOTES.len()].to_owned())
        .font_size(13.0)
        .color(MUTED_COLOR);
    row()
        .height(ROW_HEIGHT)
        .padding(12.0)
        .gap(12.0)
        .radius(12.0)
        .background(move || {
            if is_selected.get() {
                SELECTED_COLOR
            } else {
                ROW_COLOR
            }
        })
        .on_tap(move || is_selected.update(|selected| *selected = !*selected))
        .child(dot)
        .child(column().gap(2.0).child(title).child(note))
}

fn row_height(index: usize, extra: f32) -> f32 {
    if index.is_multiple_of(2) {
        ROW_HEIGHT
    } else {
        ROW_HEIGHT + extra
    }
}

fn screen(kind: Kind, count: usize, position: Signal<f64>) -> Element {
    let rows = match kind {
        Kind::Mounted => scroll().children((0..count).map(|index| item(signal(index)))),
        Kind::Fixed => list(count, ROW_HEIGHT, item),
        Kind::Variable { extra } => {
            let heights: Vec<f32> = (0..count).map(|index| row_height(index, extra)).collect();
            variable_list(heights, item)
        }
        Kind::Measured { extra } => {
            let estimate = ROW_HEIGHT + extra / 2.0;
            measured_list(count, estimate, move |index| {
                item(index).height(move || row_height(index.get(), extra))
            })
        }
        Kind::Sections => return sections::screen(count, position),
    };
    let header = column()
        .padding_edges(|| {
            let covered = Insets {
                bottom: 0.0,
                ..safe_area()
            };
            covered + Insets::all(16.0)
        })
        .gap(2.0)
        .child(text("Aratu").font_size(22.0).color(TEXT_COLOR))
        .child(
            text(format!("{count} rows"))
                .font_size(14.0)
                .color(MUTED_COLOR),
        );
    let rows = rows
        .position(position)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(16.0)
        })
        .gap(8.0);
    column()
        .fill()
        .background(BACKGROUND)
        .child(header)
        .child(rows)
}

aratu_ui::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn every_kind_of_list_shows_the_same_first_row() {
        let kinds = [
            Kind::Mounted,
            Kind::Fixed,
            Kind::Variable { extra: 20.0 },
            Kind::Measured { extra: 20.0 },
            Kind::Sections,
        ];
        for kind in kinds {
            let app = Headless::new(400.0, 800.0, 1.0, move || screen(kind, 100, signal(0.0)));
            assert!(app.find("Row 1").is_some());
        }
    }
}
