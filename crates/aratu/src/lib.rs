//! Apps for iOS, Android and the desktop, with one code base in Rust.

#[cfg(feature = "components")]
pub use aratu_components as components;
#[cfg(feature = "system")]
pub use aratu_system as system;
pub use aratu_ui::*;
#[cfg(feature = "web")]
pub use aratu_web as web;

#[cfg(feature = "dynamic")]
pub use aratu_dylib::{reload_entry, run, run_with};

/// Defines the entry points of an app from its `run` function, in the root of its library.
///
/// ```no_run
/// # use aratu::{Config, Error, text};
/// aratu::main!(run);
///
/// pub fn run() -> Result<(), Error> {
///     aratu::run(Config::default(), || text("Hello"))
/// }
/// # fn main() {}
/// ```
#[macro_export]
macro_rules! main {
    ($run:expr) => {
        $crate::android_main!($run);
        $crate::reload_entry!($run);
    };
}

#[doc(hidden)]
#[cfg(not(feature = "dynamic"))]
#[macro_export]
macro_rules! reload_entry {
    ($run:expr) => {};
}

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct ReadmeExamples;
