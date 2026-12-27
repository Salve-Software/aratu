//! How far something got, or that it is going on.

use std::f32::consts::TAU;
use std::rc::Rc;

use aratu_ui::{
    Align, Element, Icon, IntoProp, Phrase, icon, percent, repeat, row, runs_from_right, signal,
};

use crate::theme;

pub(crate) const ARC: Icon = Icon::new(include_str!("../icons/spinner.svg"));
const TURN_SECONDS: f32 = 0.8;
const BAR_HEIGHT: f32 = 4.0;

/// An arc that turns while something of unknown length goes on.
#[track_caller]
pub fn spinner() -> Element {
    let angle = signal(0.0);
    repeat(angle, TAU, TURN_SECONDS);
    let arc = icon(ARC)
        .align_self(Align::Center)
        .font_size(24.0)
        .color(theme::accent)
        .rotation(angle)
        .accessibility_label(|| Phrase::Loading.text());
    clockwise(arc)
}

// A twentieth of what a spinner takes, which an app that is not mirrored does without.
pub(crate) fn clockwise(arc: Element) -> Element {
    if runs_from_right() {
        arc.left_to_right()
    } else {
        arc
    }
}

/// A bar filled up to a fraction, from 0 to 1.
#[track_caller]
pub fn progress_bar<Kind>(fraction: impl IntoProp<f32, Kind>) -> Element {
    let fraction = fraction.into_reader();
    let part: Rc<dyn Fn() -> f32> = Rc::new(move || part_of_whole(fraction()));
    let read = Rc::clone(&part);
    let filled = row()
        .width_fraction(move || part())
        .radius(BAR_HEIGHT / 2.0)
        .background(theme::filled);
    row()
        .height(BAR_HEIGHT)
        .shrink(0.0)
        .radius(BAR_HEIGHT / 2.0)
        .background(theme::trough)
        .accessibility_label(|| Phrase::Progress.text())
        .accessibility_value(move || percent(read()))
        .child(filled)
}

// Nothing of nothing is not a number.
fn part_of_whole(fraction: f32) -> f32 {
    if fraction.is_nan() {
        0.0
    } else {
        fraction.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;

    #[test]
    fn a_spinner_turns_in_its_place_in_a_column() {
        let page = || column().fill().child(spinner());
        let mut app = Headless::new(390.0, 100.0, 1.0, page);
        for _ in 0..4 {
            let [x, y, width, height] = app.find("Loading").expect("the arc").frame;
            let frame = [x, y, width, height].map(f32::round);
            assert_eq!(frame, [183.0, 0.0, 24.0, 24.0]);
            app.advance(f64::from(TURN_SECONDS) / 4.0);
        }
    }

    #[test]
    fn a_spinner_turns_clockwise_in_each_language() {
        let [one, other] = [false, true].map(|is_mirrored| {
            Headless::set_right_to_left(is_mirrored);
            let mut app = Headless::new(100.0, 100.0, 1.0, || column().fill().child(spinner()));
            app.advance(f64::from(TURN_SECONDS) / 8.0);
            app.picture()
        });
        assert!(one.pixels() == other.pixels());
    }
}
