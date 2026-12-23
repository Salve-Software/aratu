//! How far something got, or that it is going on.

use std::f32::consts::TAU;

use aratu_ui::{Element, Icon, icon, repeat, row, signal};

use crate::theme;

const ARC: Icon = Icon::new(include_str!("../icons/spinner.svg"));
const TURN_SECONDS: f32 = 0.8;
const BAR_HEIGHT: f32 = 4.0;

/// An arc that turns while something of unknown length goes on.
#[track_caller]
pub fn spinner() -> Element {
    let angle = signal(0.0);
    repeat(angle, TAU, TURN_SECONDS);
    icon(ARC)
        .font_size(24.0)
        .color(theme::accent)
        .rotation(move || angle.get())
        .accessibility_label("Loading")
}

/// A bar filled up to a fraction, from 0 to 1.
#[track_caller]
pub fn progress_bar(fraction: impl Fn() -> f32 + 'static) -> Element {
    let fraction = std::rc::Rc::new(fraction);
    let read = std::rc::Rc::clone(&fraction);
    let filled = row()
        .width_fraction(move || fraction().clamp(0.0, 1.0))
        .radius(BAR_HEIGHT / 2.0)
        .background(theme::accent);
    row()
        .height(BAR_HEIGHT)
        .shrink(0.0)
        .radius(BAR_HEIGHT / 2.0)
        .background(theme::field)
        .accessibility_label("Progress")
        .accessibility_value(move || format!("{:.0}%", read().clamp(0.0, 1.0) * 100.0))
        .child(filled)
}
