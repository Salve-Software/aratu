//! The phone of a test, which wakes the app when the test says so.

use std::time::Duration;

use aratu_ui::{Error, Headless, on_test_phone};

use crate::{Wake, work};

#[derive(Default)]
struct Interval(Option<Duration>);

pub(crate) fn set_interval(interval: Option<Duration>) {
    on_test_phone(|kept: &mut Interval| kept.0 = interval);
}

/// Returns how often a headless app asked to be woken, for tests.
pub fn refreshes_every() -> Option<Duration> {
    on_test_phone(|kept: &mut Interval| kept.0)
}

/// Closes a headless app and wakes it by its `run`, for tests: `wake(&mut app, run, [("chat", "7")])`, or with
/// `[]` as its time had come. It returns when the work is done, and `app.relaunch(run)` opens the app again.
pub fn wake<const N: usize>(
    app: &mut Headless,
    run: impl FnOnce() -> Result<(), Error>,
    data: [(&str, &str); N],
) {
    let data = data.map(|(name, value)| (name.to_owned(), value.to_owned()));
    app.work_unseen(run, || work::work_for(Wake { data: data.into() }));
}
