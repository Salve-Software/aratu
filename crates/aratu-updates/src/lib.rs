//! What changed in an app since a store gave it out. The app looks for it at an address, has it from its next start or
//! at once, and goes back to what the store gave out if it breaks. `updates` in `Cargo.toml` is enough for that.
#![expect(
    unsafe_code,
    reason = "the system enters the app here, and an update has its addresses"
)]

mod about;
mod again;
mod began;
mod disk;
#[cfg(feature = "entry")]
mod entry;
mod look;
#[cfg(all(target_os = "android", feature = "entry"))]
mod natives;
mod proof;
mod start;
mod state;

use std::{fmt, io};

#[doc(hidden)]
pub use aratu_patch::Called;
use aratu_ui::{Headless, fact, is_played, is_unseen, on_test_phone};
#[doc(hidden)]
pub use began::Running;
use proof::Proof;
use serde::{Deserialize, Serialize};
#[doc(hidden)]
pub use start::begin;
use start::started;

/// Why the app does not know whether there is something new.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Error {
    /// The app is not of a kind that gets updates: it runs from `cargo` or `aratu run`, or in a test.
    NotForThisApp,
    Network(aratu_ui::net::Error),
    /// What is at the address is not signed with the key of the app.
    NotSigned,
    Disk(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotForThisApp => write!(f, "only an app of `aratu build` gets updates"),
            Self::Network(error) => write!(f, "{error}"),
            Self::NotSigned => write!(f, "the update is not signed with the key of the app"),
            Self::Disk(error) => write!(f, "the update cannot be kept: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<aratu_ui::net::Error> for Error {
    fn from(error: aratu_ui::net::Error) -> Self {
        Self::Network(error)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Disk(error.to_string())
    }
}

#[derive(Default)]
struct OnTestPhone {
    running: Option<u32>,
}

/// Returns the number of the update that the app runs with. It is `None` for the app as the store gave it out.
pub fn running() -> Option<u32> {
    if Headless::is_asked() {
        return on_test_phone(|phone: &mut OnTestPhone| phone.running);
    }
    fact(|| "the update of the app".into(), start::running)
}

/// Returns the number of the update that the app has from its next start, once it is there. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn waiting() -> Option<u32> {
    look::waiting()
}

/// Has the app begin again now with the update that waits, on the screen that it shows. Returns whether it does: one that
/// changes more than the app itself, such as Aratu, waits for the next start.
pub fn apply_now() -> bool {
    if Headless::is_asked() {
        let number = look::waiting_untracked();
        look::set_waiting(None);
        return number.is_some_and(|number| {
            run_with(Some(number));
            true
        });
    }
    let applies = || again::begin_again().map_err(|error| eprintln!("aratu: {error}"));
    fact(
        || "it begins again with an update".into(),
        || applies() == Ok(true),
    )
}

/// Looks for an update now. An app does so by itself after it opened, and when somebody comes back to it.
pub async fn look() -> Result<Option<u32>, Error> {
    look::look().await
}

/// Has this phone take an update before others do, also one that is given to nobody yet, with `--share 0`. It is for
/// who tries them first, and stays until it is `false`.
pub fn take_early(is_early: bool) {
    if let Some(started) = started().filter(|_| !Headless::is_running()) {
        let kept = started.disk.change(|state| state.is_early = is_early);
        if let Err(error) = kept {
            eprintln!("aratu: that this phone takes updates early is not kept: {error}");
        }
    }
}

/// Has an update wait for the next start of a headless app, for tests.
pub fn arrive(number: u32) {
    look::set_waiting(Some(number));
}

/// Has a headless app run with an update, for tests.
pub fn run_with(number: Option<u32>) {
    on_test_phone(|phone: &mut OnTestPhone| phone.running = number);
}

/// Looks for updates from now on. `aratu::run` calls it.
#[doc(hidden)]
pub fn prepare() {
    if Headless::is_asked() || !fact(|| "it takes updates".into(), || started().is_some()) {
        return;
    }
    let of_this_start =
        |started: &start::Started| Proof::of_this_start(&started.disk, began::how());
    let proof = started().and_then(of_this_start);
    if let Some(proof) = proof.filter(|_| !is_played()) {
        Box::leak(Box::new(proof)).follow();
    }
    if !is_unseen() {
        look::look_from_now_on();
    }
}
