//! What changed in an app since a store gave it out, as a file. A tool finds it in two builds, and the app makes it
//! part of itself: functions as data, which the interpreter runs among those of the program.
#![expect(
    unsafe_code,
    reason = "a patch has the addresses of a program, and goes between its functions"
)]

mod build;
mod bytes;
mod key;
mod list;
mod load;
#[cfg(any(test, feature = "make"))]
pub mod make;
mod patch;
#[cfg(all(test, target_arch = "aarch64", unix, not(target_os = "android")))]
mod tests;
#[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
mod threads;

#[doc(hidden)]
pub use build::build_of;
#[doc(hidden)]
pub use bytes::KIND;
#[cfg(any(test, feature = "make"))]
pub use key::SecretKeyOfApp;
#[doc(hidden)]
pub use key::digits_of;
pub use key::{Key, NotSigned};
pub use list::{List, Listed};
pub use load::{Called, Loaded, Refused};
pub use patch::{
    Damaged, Data, Function, OfSystem, OfThread, Patch, Reference, Root, To, Way, Words,
};
