//! The turns of an app that has the main thread for itself: there is nothing to do for one to begin.

#![expect(
    clippy::unnecessary_wraps,
    clippy::unused_self,
    reason = "it is called as one of several apps is"
)]

/// The app that something of the system belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AppId;

pub(crate) struct Turn;

#[cfg(target_os = "ios")]
pub(crate) fn each_app(act: impl Fn()) {
    act();
}

impl AppId {
    /// Returns the app that has the turn, or the last one that had it.
    pub fn current() -> Self {
        Self
    }

    pub(crate) fn begin_turn(self) -> Option<Turn> {
        Some(Turn)
    }

    pub(crate) fn run_soon(self, act: impl FnOnce()) {
        act();
    }
}
