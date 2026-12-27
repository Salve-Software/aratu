//! What an app does for a user who asked for less motion.

mod animations;
mod fingers;
mod screens;
mod transitions;

use aratu_shell::Preferences;

use crate::{Element, Headless, Rgba, column, row};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const LESS: Preferences = Preferences {
    reduced_motion: true,
    ..Preferences::NONE
};
const VIEW: (f32, f32) = (300.0, 400.0);

fn open(preferences: Preferences, root: impl FnOnce() -> Element) -> Headless {
    Headless::set_preferences(preferences);
    let app = Headless::new(VIEW.0, VIEW.1, 1.0, root);
    Headless::set_preferences(Preferences::NONE);
    app
}

fn calm(root: impl FnOnce() -> Element) -> Headless {
    open(LESS, root)
}

fn dot() -> Element {
    row().size(20.0, 20.0).shrink(0.0).background(RED)
}

fn alone(element: Element) -> Element {
    column().fill().align(crate::Align::Start).child(element)
}

// Where the boxes of a color are, with their opacity, from the first in the scene.
fn drawn(app: &Headless, color: Rgba) -> Vec<([f32; 4], f32)> {
    let scene = app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let boxes = layers.flat_map(|layer| {
        let (place, quads) = (layer.placement(), &layer.quads);
        let boxes = quads.rects().iter().zip(quads.styles());
        boxes.filter_map(move |(rect, style)| {
            let [across, down] = place.offset;
            let moved = rect.at(rect.x + across, rect.y + down);
            let rect = place.transform.bounds(moved);
            let is_it = style.fill == color && rect.w > 0.0;
            is_it.then_some(([rect.x, rect.y, rect.w, rect.h], place.opacity))
        })
    });
    boxes.collect()
}

fn place(app: &Headless, color: Rgba) -> [f32; 4] {
    drawn(app, color).first().expect("it is drawn").0
}

fn opacity(app: &Headless, color: Rgba) -> f32 {
    drawn(app, color).first().expect("it is drawn").1
}
