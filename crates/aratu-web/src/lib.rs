//! Web pages as elements, shown by the web view of the system.
#![cfg_attr(
    any(target_vendor = "apple", target_os = "android"),
    expect(
        unsafe_code,
        reason = "the web views of the system are Objective-C and Java"
    )
)]

mod address;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod controller;
mod event;
mod page;
mod rules;
mod script;
mod source;
mod test_browser;
#[cfg(test)]
mod tests;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;
mod view;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
pub use event::LoadError;
pub use page::Page;
pub use script::Error;
pub use test_browser::{answer_scripts_with, follow_link, post_message, scroll_to_end};
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;
