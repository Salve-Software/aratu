//! The clock of the UI, which tests can control.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static TOLD: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(crate) fn now() -> Instant {
    TOLD.get().unwrap_or_else(Instant::now)
}

pub(crate) fn is_told() -> bool {
    TOLD.get().is_some()
}

pub(crate) fn tell(time: Option<Instant>) {
    TOLD.set(time);
}
