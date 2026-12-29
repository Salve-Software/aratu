//! Computers, where an app runs while it is open.

use std::time::Duration;

use crate::{Wake, work};

pub(crate) fn prepare() {}

pub(crate) fn want(_interval: Option<Duration>) {}

pub(crate) fn begin(wake: Wake, done: impl FnOnce() + 'static) {
    work::came(wake, |_| done());
}
