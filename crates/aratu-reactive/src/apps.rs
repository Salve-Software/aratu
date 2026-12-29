//! Several apps on one thread, one of which is the current one. They share their signals. An effect runs
//! while the app that made it is current, and until then it waits.

use crate::runtime;

/// One of the apps of this thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppId(u32);

impl AppId {
    /// Adds an app. `wake` is called when one of its effects begins to wait for it.
    pub fn open(wake: impl Fn() + 'static) -> Self {
        Self(runtime::apps::open(wake))
    }

    /// Returns a number that no other app of the thread has, from 1 on.
    pub fn number(self) -> u32 {
        self.0
    }

    /// Makes it the current app. Its effects wait until `run_waiting`, for what they change to be there.
    pub fn make_current(self) {
        runtime::apps::switch_to(self.0);
    }

    /// Removes the app. What it made and nobody disposed goes on without it.
    pub fn close(self) {
        runtime::apps::close(self.0);
    }
}

/// Leaves the thread with no current app, until the next one is.
pub fn leave_current() {
    runtime::apps::switch_to(runtime::apps::NOBODY);
}

/// Runs the effects that waited for the current app.
pub fn run_waiting() {
    runtime::apps::run_waiting();
}

/// Returns whether an effect, a `batch` or a scope runs, in the middle of which no other app can come.
pub fn is_at_work() -> bool {
    runtime::apps::is_at_work()
}
