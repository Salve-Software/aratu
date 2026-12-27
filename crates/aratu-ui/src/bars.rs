//! A screen without the bars of the phone.

use crate::{Headless, Held, IntoProp, hold_while};

thread_local! {
    static HIDDEN: Held = const { Held::new(set) };
}

/// Hides the status bar and the bar of gestures while `when` is true, for a photo or a drawing, until the
/// screen that calls it closes. `safe_area` stays as it is with them, so nothing moves.
#[track_caller]
pub fn hide_system_bars<Kind>(when: impl IntoProp<bool, Kind>) {
    hold_while(&HIDDEN, "hide_system_bars", when.into_reader());
}

pub(crate) fn are_hidden() -> bool {
    HIDDEN.with(Held::is_on)
}

fn set(is_hidden: bool) {
    if !Headless::is_running() {
        aratu_shell::set_bars_hidden(is_hidden);
    }
}
