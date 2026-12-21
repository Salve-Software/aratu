//! The Android host: `java/dev/aratu/AratuActivity.java` hears what only Java can, the edges of
//! the window and the input method, and this carries it to and from the shell.
#![cfg(target_os = "android")]

mod bridge;

pub use bridge::{Bridge, Edit, Event};
