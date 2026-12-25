//! The clock of the UI, which tests can control.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static OVERRIDE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Returns the time of the app, to measure how long something takes. In a test it goes on with
/// `Headless::advance`. Other threads have the time of the system.
pub fn now() -> Instant {
    OVERRIDE.get().unwrap_or_else(Instant::now)
}

pub(crate) fn is_overridden() -> bool {
    OVERRIDE.get().is_some()
}

pub(crate) fn set_override(time: Option<Instant>) {
    OVERRIDE.set(time);
}
