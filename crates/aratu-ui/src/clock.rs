//! The clock of the UI, which tests can control.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static OVERRIDE: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(crate) fn now() -> Instant {
    OVERRIDE.get().unwrap_or_else(Instant::now)
}

pub(crate) fn is_overridden() -> bool {
    OVERRIDE.get().is_some()
}

pub(crate) fn set_override(time: Option<Instant>) {
    OVERRIDE.set(time);
}
