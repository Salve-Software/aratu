//! How many closures ran, which only a build for development counts.

use std::cell::Cell;

const IS_DEVELOPMENT: bool = cfg!(debug_assertions);

thread_local! {
    static RUNS: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn note_run() {
    if IS_DEVELOPMENT {
        RUNS.set(RUNS.get().saturating_add(1));
    }
}

/// Returns how many effects and memos ran on this thread since the last call.
#[doc(hidden)]
#[must_use]
pub fn take_runs() -> u32 {
    RUNS.take()
}
