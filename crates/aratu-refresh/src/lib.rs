//! What an app does while nobody sees it: it looks for something new, now and then or as its server says so.
//! Computers wake no app.
#![cfg_attr(
    target_os = "ios",
    expect(unsafe_code, reason = "BackgroundTasks is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod apple;
#[cfg(any(target_os = "ios", target_os = "android"))]
mod aside;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod desktop;
#[cfg(all(target_os = "ios", target_abi = "sim"))]
mod simulator;
mod test_phone;
#[cfg(test)]
mod tests;
mod work;

use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use aratu_ui::Headless;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
use apple as platform;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use desktop as platform;
pub use test_phone::{refreshes_every, wake};
#[doc(hidden)]
pub use work::{begin, has_work};

/// Why the system woke the app. `data` is what a server put into a message without a title, and empty when the
/// time had come.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    pub data: BTreeMap<String, String>,
}

/// Sets what the app does when the system wakes it, with no screen and in less than 25 seconds. It belongs in
/// `run`, before `aratu::run`: nothing after that is done then.
pub fn on_refresh<F: Future<Output = ()> + 'static>(work: impl Fn(Wake) -> F + 'static) {
    work::set(Box::new(move |wake| Box::pin(work(wake))));
}

/// Has the system wake the app about this often, a quarter of an hour at least, until `stop_refreshing`. It
/// decides when, by the battery and by how often the app is used.
pub fn refresh_every(interval: Duration) {
    want(Some(interval));
}

/// Has the system no longer wake the app now and then. A server still can.
pub fn stop_refreshing() {
    want(None);
}

fn want(interval: Option<Duration>) {
    if Headless::is_running() {
        test_phone::set_interval(interval);
    } else {
        platform::want(interval);
    }
}

/// Gets ready for the system to wake the app. `aratu::run` calls it.
#[doc(hidden)]
pub fn prepare() {
    platform::prepare();
}
