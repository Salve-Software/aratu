//! Files that are fetched and sent while the app is out of sight, and after it has ended.
#![cfg_attr(
    target_os = "ios",
    expect(unsafe_code, reason = "a background session is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod apple;
#[cfg(not(target_os = "ios"))]
mod carrier;
mod center;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod desktop;
mod engine;
mod headless;
#[cfg(any(target_os = "ios", test))]
mod label;
mod patience;
mod place;
mod record;
mod store;

use std::path::PathBuf;

use aratu_ui::net::{Error, Request, Response, Result};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
use apple as platform;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use desktop as platform;
use place::Place;
use record::{Id, Kind};

/// How far a transfer is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing was asked for, or it was removed.
    Idle,
    /// It waits for a network, or for others that go before it.
    Waiting,
    Going,
    /// `stop` was called. `start` goes on from there.
    Stopped,
    /// The file is there, or the server has answered.
    Done,
    /// `start` tries again. A download goes on from what is there.
    Failed(Error),
}

/// How many bytes are there or were sent, and of how many, if the server said so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bytes {
    pub done: u64,
    pub whole: Option<u64>,
}

/// A file that is fetched, or a request with files that is sent. It goes on while the app is out of sight, and
/// after the system has ended it. Copies are the same transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer(Id);

/// Returns the transfer that brings a file to a place of the app, whose folder is made. Nothing is asked for
/// before `start`. If the file is there already, it is `State::Done`.
pub fn download(request: impl Into<Request>, file: impl Into<PathBuf>) -> Transfer {
    let place = Place::of(&file.into());
    let name = place.to_string();
    Transfer(center::describe(
        name,
        Kind::Download(place),
        request.into(),
    ))
}

/// Returns the transfer that sends a request with its files, by a name that the app gives it. Nothing is sent
/// before `start`. A file that is the whole body has to stay where it is until then.
pub fn upload(name: impl Into<String>, request: impl Into<Request>) -> Transfer {
    Transfer(center::describe(name.into(), Kind::Upload, request.into()))
}

/// Returns the transfers that were started and not removed since, also before the app was opened, in the order
/// in which they began. Reactive.
pub fn transfers() -> Vec<Transfer> {
    center::all().into_iter().map(Transfer).collect()
}

/// Has the system tell of transfers that end while the app is out of sight. `aratu::run` calls it.
#[doc(hidden)]
pub fn prepare() {
    platform::prepare();
}

impl Transfer {
    /// Returns the name of an upload, or the place of a download, as `data/harbor.mp4`.
    pub fn name(self) -> String {
        center::name(self.0)
    }

    /// Tells what it is to the user, who started it. With a title, Android 14 and later goes on with it as long
    /// as it takes, and shows it in a notification. Without one it may pause there after some minutes.
    pub fn title(self, title: impl Into<String>) -> Self {
        let title = title.into();
        center::change(self.0, |record| record.title = Some(title));
        self
    }

    /// Waits for a network that does not cost by the byte, such as Wi-Fi.
    pub fn unmetered(self) -> Self {
        center::change(self.0, |record| record.is_unmetered = true);
        self
    }

    /// Begins, or goes on after `stop` or an error. One that is under way or done stays as it is.
    pub fn start(self) {
        center::start(self.0);
    }

    /// Stops, and keeps what is there for `start` to go on from.
    pub fn stop(self) {
        center::stop(self.0);
    }

    /// Ends it and forgets it, with the file of a download, whether that is whole or not.
    pub fn remove(self) {
        center::remove(self.0);
    }

    /// Returns how far it is. Reactive.
    pub fn state(self) -> State {
        center::state(self.0)
    }

    /// Returns how much of it is done, from 0 to 1, as a `progress_bar` takes it. Reactive. It is 0 as long as
    /// the server has not said how long the file is.
    pub fn progress(self) -> f32 {
        let Bytes { done, whole } = self.bytes();
        let whole = whole.filter(|whole| *whole > 0);
        whole.map_or(0.0, |whole| (done as f64 / whole as f64) as f32)
    }

    /// Returns how many bytes are done, and of how many. Reactive.
    pub fn bytes(self) -> Bytes {
        center::bytes(self.0)
    }

    /// Returns what the server answered, also if that was an error status. That of a download comes without the
    /// file. Reactive.
    pub fn answer(self) -> Option<Response> {
        center::answer(self.0)
    }

    /// Waits until it is done or has failed. The app may be opened again before that: `transfers` has it then.
    pub async fn finished(self) -> Result<Response> {
        center::finished(self.0).await
    }
}

#[cfg(test)]
mod test_server;
#[cfg(test)]
mod tests;
