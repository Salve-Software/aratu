//! The Android host: the activity's window, its vsync, and what only its Java side hears.
#![cfg(target_os = "android")]

mod bridge;
mod choreographer;
mod commit;
pub mod images;
mod window;

pub use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent, input};
pub use bridge::{Bridge, Edit, Event, Item, Way};
pub use choreographer::Choreographer;
pub use commit::after_commit;
pub use ndk::looper::{ForeignLooper, Poll, ThreadLooper};
pub use window::Window;
