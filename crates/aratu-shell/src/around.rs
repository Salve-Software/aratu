//! The app in another language that shows this one as a screen of its own. What the two tell each other
//! is JSON.

#[cfg(target_os = "android")]
pub use aratu_android::around::{answer, follow, given};
#[cfg(all(target_os = "android", feature = "hosted"))]
pub use aratu_android::around::{can_leave, leave};
#[cfg(all(target_os = "ios", feature = "hosted"))]
pub use aratu_metal::uikit::around::{answer, can_leave, follow, given, leave};
#[cfg(not(any(target_os = "android", all(target_os = "ios", feature = "hosted"))))]
pub use nobody::{answer, follow, given};
#[cfg(all(feature = "hosted", not(any(target_os = "android", target_os = "ios"))))]
pub use nowhere::{can_leave, leave};

#[cfg(not(any(target_os = "android", all(target_os = "ios", feature = "hosted"))))]
mod nobody {
    /// Returns what the app around gives.
    pub fn given() -> Option<String> {
        None
    }

    /// Calls `on_change` when the app around gives something else.
    pub fn follow(_on_change: impl Fn() + Send + Sync + 'static) {}

    /// Tells the app around something. Returns whether there is one.
    pub fn answer(_json: &str) -> bool {
        false
    }
}

#[cfg(all(feature = "hosted", not(any(target_os = "android", target_os = "ios"))))]
mod nowhere {
    /// Returns whether the app around shows something else once this one is left.
    pub fn can_leave() -> bool {
        false
    }

    /// Closes the screen of the app around that this app is.
    pub fn leave() {}
}
