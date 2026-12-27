//! The app in another language that shows this one as a screen of its own. What the two tell each other
//! is JSON.

#[cfg(target_os = "android")]
pub use aratu_android::around::{answer, follow, given};
#[cfg(not(target_os = "android"))]
pub use nobody::{answer, follow, given};

#[cfg(not(target_os = "android"))]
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
