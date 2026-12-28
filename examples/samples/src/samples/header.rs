//! A picture at the top, under the clock, which goes away as the page scrolls. The clock can be read on both.

use aratu::prelude::*;

const HEIGHT: f32 = 320.0;
const TIDES: [(&str, [(&str, &str); 4]); 3] = [
    (
        "Today",
        [
            ("00:12", "0.3 m"),
            ("06:25", "1.2 m"),
            ("12:31", "0.4 m"),
            ("18:40", "1.4 m"),
        ],
    ),
    (
        "Tomorrow",
        [
            ("00:51", "0.2 m"),
            ("07:04", "1.3 m"),
            ("13:12", "0.3 m"),
            ("19:20", "1.5 m"),
        ],
    ),
    (
        "Wednesday",
        [
            ("01:30", "0.1 m"),
            ("07:45", "1.3 m"),
            ("13:54", "0.3 m"),
            ("20:02", "1.5 m"),
        ],
    ),
];

pub(crate) fn sample() -> Element {
    let words = column()
        .gap(16.0)
        .padding_edges(|| sides() + Insets::top(16.0) + Insets::bottom(16.0 + safe_area().bottom))
        .child(body(
            "Boats go in by the right side of the island, at low tide too.",
        ))
        .children(TIDES.map(day));
    scroll().fill().child(picture()).child(words)
}

fn sides() -> Insets {
    let Insets { left, right, .. } = safe_area();
    Insets::left(16.0 + left) + Insets::right(16.0 + right)
}

fn picture() -> Element {
    let dusk = Gradient::new([
        Rgba::hex(0x14213d),
        Rgba::hex(0x9d4b62),
        Rgba::hex(0xf2a65a),
    ]);
    column()
        .height(HEIGHT)
        .shrink(0.0)
        .justify(Justify::End)
        .gap(4.0)
        .padding_edges(|| sides() + Insets::bottom(16.0))
        .gradient(dusk)
        .child(title("Harbor of Santos").color(Rgba::BLACK))
        .child(caption("High tide at 18:40").color(Rgba::BLACK))
}

fn day((name, tides): (&'static str, [(&'static str, &'static str); 4])) -> Element {
    let row = |(when, how_high)| list_row(when).trailing(body(how_high));
    card().child(heading(name)).children(tides.map(row))
}
