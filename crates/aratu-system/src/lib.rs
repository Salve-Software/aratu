//! What an app asks of the system without a permission: links, sharing, the clipboard, photos, its
//! directories and values kept on the disk. Linux and Windows have only links and directories.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "UIKit and AppKit are Objective-C")
)]
#![cfg_attr(
    target_os = "android",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "the macro expands to it where thread locals are not native"
    )
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;
mod directories;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "macos")]
mod macos;
mod persisted;
#[cfg(target_os = "ios")]
mod photo_picker;

use std::path::{Path, PathBuf};

use aratu_ui::{Headless, reply};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(target_os = "macos")]
use macos as platform;

pub use directories::{cache_directory, data_directory};
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub use ios::present;
pub use persisted::persisted;

/// Opens an address in the browser, or in the app that has its scheme.
pub fn open_url(url: &str) {
    if !Headless::is_running() {
        platform::open_url(url);
    }
}

/// Lets the user send a text or a link to another app.
pub fn share(text: &str) {
    if !Headless::is_running() {
        platform::share_text(text);
    }
}

/// Lets the user send a file to another app. Android only shares those in the directories of the app.
pub fn share_file(path: impl AsRef<Path>) {
    if !Headless::is_running() {
        platform::share_file(path.as_ref());
    }
}

/// Puts a text on the clipboard.
pub fn copy(text: &str) {
    if !Headless::is_running() {
        platform::copy(text);
    }
}

/// Returns the text on the clipboard, if there is one and the user allows it.
pub async fn paste() -> Option<String> {
    if Headless::is_running() {
        return None;
    }
    let (sender, text) = reply();
    platform::paste(sender);
    text.await.flatten()
}

/// Lets the user choose up to `limit` photos. They are copied to the cache directory.
pub async fn pick_photos(limit: usize) -> Vec<PathBuf> {
    if limit == 0 || Headless::is_running() {
        return Vec::new();
    }
    let (sender, photos) = reply();
    platform::pick_photos(limit, sender);
    photos.await.unwrap_or_default()
}
