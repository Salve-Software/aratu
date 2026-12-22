//! The time the UI of a thread goes by: the system's, or the one a headless app was told.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static TOLD: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(crate) fn now() -> Instant {
    TOLD.get().unwrap_or_else(Instant::now)
}

/// Whether it is a headless app's.
pub(crate) fn is_told() -> bool {
    TOLD.get().is_some()
}

/// Has it be a time until it is told another, or the system's again.
pub(crate) fn tell(time: Option<Instant>) {
    TOLD.set(time);
}
