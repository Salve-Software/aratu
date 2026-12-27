//! Three rings that fill as far as each goal was reached.

use std::f32::consts::{FRAC_PI_2, TAU};

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::{Element, Rgba, Spring, canvas, column, row, signal, spring, spring_from, text};

use crate::{ACCENT, muted_color, text_color};

const WIDTH: f32 = 14.0;
const GAP: f32 = 4.0;
const MOTION: Spring = Spring::new(1.2, 1.0);

struct Goal {
    name: &'static str,
    reached: f32,
    color: Rgba,
}

const GOALS: [Goal; 3] = [
    Goal {
        name: "Walked",
        reached: 0.86,
        color: Rgba::hex(0xf0592b),
    },
    Goal {
        name: "Swam",
        reached: 0.62,
        color: ACCENT,
    },
    Goal {
        name: "Slept",
        reached: 0.94,
        color: Rgba::hex(0x6d5bd0),
    },
];

pub(crate) fn card() -> Element {
    let part = signal(0.0);
    spring(part, 1.0, MOTION);
    let again = text("Again").font_size(15.0).color(ACCENT).padding(6.0);
    let again = again.on_tap(move || spring_from(part, 0.0, 1.0, MOTION));
    let rings = canvas(move |canvas| draw(canvas, part.get()))
        .size(132.0, 132.0)
        .accessibility_hidden();
    let names = GOALS.iter().map(|goal| {
        let name = text(goal.name).font_size(15.0).color(muted_color());
        let reached = format!("{:.0}%", goal.reached * 100.0);
        let reached = text(reached).font_size(20.0).bold().color(goal.color);
        column().child(reached).child(name)
    });
    let content = row().gap(24.0).center().child(rings);
    crate::card("Today", again).child(content.child(column().gap(6.0).children(names)))
}

fn draw(canvas: &mut Canvas, part: f32) {
    let [width, height] = canvas.size();
    let center = [width / 2.0, height / 2.0];
    let mut radius = (width - WIDTH) / 2.0;
    let track = text_color()().with_opacity(0.08);
    for goal in &GOALS {
        canvas.stroke(&Path::circle(center, radius), Stroke::new(WIDTH), track);
        let reached = Path::arc(center, radius, -FRAC_PI_2, goal.reached * part * TAU);
        canvas.stroke(&reached, Stroke::new(WIDTH).rounded(), goal.color);
        radius -= WIDTH + GAP;
    }
}
