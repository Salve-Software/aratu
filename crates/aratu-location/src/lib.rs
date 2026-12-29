//! Where the phone is, once or as it moves, while the app is in sight, and how far one place is from
//! another. Linux and Windows do not know where they are.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "CoreLocation is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;
mod news;
mod position;
mod search;
mod test_phone;

pub use aratu_geo::Place;
pub use aratu_system::Permission;
use aratu_system::ServicePermission;
use aratu_ui::{
    AppState, Headless, Memo, Signal, app_state, background_outside, effect, memo, signal, spawn,
    untrack,
};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;
pub use position::{Accuracy, Position};
pub use test_phone::set_position;

/// Why it is not known where the phone is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    /// The phone has not found it, or not yet.
    #[error("the place is not known")]
    NotFound,
    /// The user does not let the app know it.
    #[error("the app may not know the place")]
    NotAllowed,
    /// The user has turned it off for all apps.
    #[error("the phone may not look for its place")]
    TurnedOff,
}

thread_local! {
    static PERMISSION: ServicePermission =
        const { ServicePermission::new(platform::permission, platform::request_permission) };
}

/// Returns whether the user lets the app know where the phone is. Reactive: it follows the settings.
pub fn permission() -> Permission {
    PERMISSION.with(ServicePermission::get)
}

/// Asks the user to let the app know where the phone is, if that is undecided. They may choose to only
/// tell the part of the town.
pub async fn request_permission() -> Permission {
    aratu_system::request_permission(&PERMISSION).await
}

/// Finds out where the phone is. It needs the permission. The longer it takes, the less exact it may
/// be, and after half a minute it is `NotFound`.
pub async fn find(accuracy: Accuracy) -> Result<Position, Error> {
    if !untrack(permission).is_granted() {
        return Err(why_not().await);
    }
    if Headless::is_asked() {
        return test_phone::position();
    }
    search::find(accuracy).await
}

/// Follows where the phone is until the scope that called it ends, and pauses while the app is out of
/// sight. It begins once there is the permission, and is `NotFound` at first.
pub fn follow(accuracy: Accuracy) -> Memo<Result<Position, Error>> {
    let here = signal(Err(Error::NotFound));
    let is_allowed = memo(|| permission().is_granted());
    let is_in_sight = memo(|| app_state() != AppState::Hidden);
    effect(move || {
        if !is_allowed.get() {
            spawn(async move { here.set(Err(why_not().await)) });
        } else if is_in_sight.get() {
            if Headless::is_asked() {
                here.set(test_phone::follow().get());
            } else {
                spawn(search::follow(accuracy, here));
            }
        }
    });
    memo(move || here.get())
}

async fn why_not() -> Error {
    if Headless::is_asked() {
        return Error::NotAllowed;
    }
    let is_on = background_outside("location is on", platform::is_turned_on);
    if is_on.await.unwrap_or(true) {
        Error::NotAllowed
    } else {
        Error::TurnedOff
    }
}

type Here = Signal<Result<Position, Error>>;
