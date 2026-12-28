//! What only tests turn on.

use std::sync::atomic::{AtomicBool, Ordering};

// The compiler sees that an app never turns it on, and leaves out all that is behind it. It does not see
// that of a thread local, which Android keeps by a call of the system.
pub(crate) struct OfTests(AtomicBool);

impl OfTests {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub(crate) fn turn_on(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(crate) fn is_on(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
