//! What the last frame took, for an app that shows it.

use std::cell::Cell;
use std::time::Duration;

use aratu_shell::FrameSample;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::tape::from_outside;

thread_local! {
    static LAST: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// Returns the CPU time of the last frame, without the wait for vsync. There is none in the first frame,
/// nor in a test.
pub fn last_frame_time() -> Option<Duration> {
    from_outside(|| LAST.get())
}

pub(crate) fn note(last: Option<FrameSample>) {
    LAST.set(last.map(|frame| frame.work()));
}

pub(crate) fn forget() {
    LAST.set(None);
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&LAST, None);
}
