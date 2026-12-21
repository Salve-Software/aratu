//! The Android host: `java/dev/aratu/AratuActivity.java` hears what only Java can, the edges of
//! the window and the input method, and this carries it to and from the shell.

#[cfg(target_os = "android")]
mod bridge;
mod edit;

#[cfg(target_os = "android")]
pub use bridge::{Bridge, Event};
pub use edit::Edit;
