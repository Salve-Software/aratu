//! The clock of the UI, which tests can control.

use std::cell::Cell;
use std::time::Instant;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::of_tests::OfTests;
use crate::tape;

static IS_CONTROLLED: OfTests = OfTests::new();
static IS_EVER_HELD: OfTests = OfTests::new();

thread_local! {
    static OVERRIDE: Cell<Option<Instant>> = const { Cell::new(None) };
    static HELD: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Returns the time of the app, to measure how long something takes. In a test it goes on with
/// `Headless::advance`. Other threads have the time of the system.
pub fn now() -> Instant {
    overridden().or_else(held).unwrap_or_else(Instant::now)
}

fn held() -> Option<Instant> {
    IS_EVER_HELD.is_on().then(|| HELD.get()).flatten()
}

pub(crate) fn hold(time: Option<Instant>) {
    IS_EVER_HELD.turn_on();
    HELD.set(time);
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&HELD, None);
}

fn overridden() -> Option<Instant> {
    is_ever_of_test().then(|| OVERRIDE.get()).flatten()
}

// As with a tape, the compiler sees that an app never is.
pub(crate) fn is_ever_of_test() -> bool {
    IS_CONTROLLED.is_on()
}

pub(crate) fn is_overridden() -> bool {
    overridden().is_some()
}

pub(crate) fn is_of_test() -> bool {
    is_overridden() && !tape::is_playing()
}

pub(crate) fn set_override(time: Option<Instant>) {
    IS_CONTROLLED.turn_on();
    OVERRIDE.set(time);
}
