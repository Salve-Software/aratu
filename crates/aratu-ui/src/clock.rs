//! The clock of the UI, which tests can control.

use std::cell::Cell;
use std::time::Instant;

use crate::of_tests::OfTests;

static IS_CONTROLLED: OfTests = OfTests::new();

thread_local! {
    static OVERRIDE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Returns the time of the app, to measure how long something takes. In a test it goes on with
/// `Headless::advance`. Other threads have the time of the system.
pub fn now() -> Instant {
    overridden().unwrap_or_else(Instant::now)
}

fn overridden() -> Option<Instant> {
    IS_CONTROLLED.is_on().then(|| OVERRIDE.get()).flatten()
}

pub(crate) fn is_overridden() -> bool {
    overridden().is_some()
}

pub(crate) fn set_override(time: Option<Instant>) {
    IS_CONTROLLED.turn_on();
    OVERRIDE.set(time);
}
