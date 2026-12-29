//! Whether the owner of the phone holds it: by the face, the finger or the code of the phone. Linux
//! and Windows tell nothing of it.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "LocalAuthentication is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;
mod test_phone;

use std::cell::Cell;

use aratu_ui::{
    AppState, Headless, Signal, app_state, ask_outside, background_outside, effect, signal, spawn,
    unowned,
};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;
pub use test_phone::{authenticate_with, set_method};

/// What the phone asks for, to know that its owner holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    /// The system has not told it yet. It takes a few frames, once.
    Unknown,
    /// Nothing: the phone has no code, and lets anybody in.
    Nothing,
    /// The code of the phone, which can also be a word or a pattern.
    Code,
    Face,
    Finger,
    /// One of the two: Android does not tell which its user has set up.
    FaceOrFinger,
}

/// Why it is not known that the owner is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    /// The user left, or another app came to the front.
    #[error("the user left without an answer")]
    Canceled,
    /// There were too many wrong tries, so the phone asks for its code before it looks again.
    #[error("nobody was recognized")]
    Failed,
    /// The phone has no code, or nothing else where the code does not count.
    #[error("the phone has nothing to know its owner by")]
    NotSetUp,
}

thread_local! {
    static METHOD: Cell<Option<Signal<Method>>> = const { Cell::new(None) };
}

/// Returns what `authenticate` asks for, for the words of a button or of a switch. Reactive: it follows
/// the settings.
pub fn method() -> Method {
    if Headless::is_asked() {
        return test_phone::method();
    }
    METHOD.get().unwrap_or_else(follow_settings).get()
}

fn follow_settings() -> Signal<Method> {
    let method = unowned(|| signal(Method::Unknown));
    METHOD.set(Some(method));
    let read = move || async move {
        let now = background_outside("unlock method", platform::method).await;
        if let Some(now) = now.filter(|now| *now != method.get_untracked()) {
            method.set(now);
        }
    };
    unowned(|| {
        effect(move || {
            if app_state() == AppState::Active || method.get_untracked() == Method::Unknown {
                spawn(read());
            }
        });
    });
    method
}

/// Asks for the face, the finger or the code of the phone, to know that its owner holds it. The user
/// reads `reason`, as in "See your cards".
pub async fn authenticate(reason: &str) -> Result<(), Error> {
    ask(reason, true).await
}

/// Like `authenticate`, but the code of the phone does not count. It is for an app that asks for a
/// password of its own after an error.
pub async fn authenticate_without_code(reason: &str) -> Result<(), Error> {
    ask(reason, false).await
}

async fn ask(reason: &str, does_code_count: bool) -> Result<(), Error> {
    assert!(
        !reason.trim().is_empty(),
        "the system shows its user why the app asks, so `reason` cannot be empty"
    );
    if Headless::is_asked() {
        return test_phone::ask(reason, does_code_count);
    }
    let question = Cell::new(None);
    let answer = ask_outside("unlock", |sender| {
        question.set(Some(platform::ask(reason, does_code_count, sender)));
    });
    answer.await.unwrap_or(Err(Error::Canceled))
}
