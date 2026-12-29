//! Notifications that a server sends, through Apple and Firebase. Computers get none.
#![cfg_attr(
    target_os = "ios",
    expect(unsafe_code, reason = "UIKit is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod apple;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod desktop;
mod message;
mod phone;
#[cfg(any(target_os = "ios", test))]
mod profile;
mod session;
#[cfg(all(target_os = "ios", target_abi = "sim"))]
mod simulator;
mod test_phone;
#[cfg(test)]
mod tests;
mod token;
#[cfg(any(target_os = "ios", target_os = "android", test))]
mod words;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
use apple as platform;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use desktop as platform;
pub use message::Message;
pub use phone::{on_message, token};
pub use test_phone::{receive, set_token};
pub use token::{Service, Token};

/// Gets ready to hear from the system. `aratu::run` calls it.
#[doc(hidden)]
pub fn prepare() {
    platform::prepare();
}
