//! Sound that the user records, such as a note that is spoken. Linux and Windows record none yet.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "AVFoundation is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod recorder;
mod test_phone;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;
mod worker;

use aratu_system::ServicePermission;
pub use aratu_system::{Permission, begin_call, end_call};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
pub use recorder::{Recorder, RecorderState};
pub use test_phone::{record_with, speak};
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;

/// Why nothing is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The user does not let the app hear them.
    #[error("the app may not use the microphone")]
    NotAllowed,
    /// There is none, or something else has it, such as a call.
    #[error("the microphone cannot be used now")]
    Unavailable,
}

thread_local! {
    static PERMISSION: ServicePermission =
        const { ServicePermission::new(platform::permission, platform::request_permission) };
}

/// Returns whether the user lets the app use the microphone. Reactive: it follows the settings.
pub fn permission() -> Permission {
    PERMISSION.with(ServicePermission::get)
}

/// Asks the user to allow the microphone, if that is undecided. `Recorder::start` does so by itself.
pub async fn request_permission() -> Permission {
    aratu_system::request_permission(&PERMISSION).await
}
