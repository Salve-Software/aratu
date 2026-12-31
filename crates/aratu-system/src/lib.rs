//! What an app asks of the system: links, sharing, the clipboard, photos, files, contacts, the calendar, its
//! directories, values kept on the disk and secrets. The user is asked for nothing here but whether the app may
//! add to their photos; other crates share `Permission`. Linux and Windows have only links, directories and a
//! file for the calendar.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "UIKit and AppKit are Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod appointments;
mod awake;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod calendar_file;
#[cfg(target_os = "ios")]
mod contact_picker;
mod contacts;
mod crash;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;
mod directories;
#[cfg(target_os = "ios")]
mod document_picker;
#[cfg(target_os = "ios")]
mod event_editor;
mod files;
mod framework;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_vendor = "apple")]
mod keychain;
#[cfg(target_os = "macos")]
mod macos;
mod permission;
mod persisted;
#[cfg(target_os = "ios")]
mod photo_picker;
#[cfg(target_vendor = "apple")]
mod photos;
#[cfg(target_os = "ios")]
mod quick_look;
mod secret;
mod sound;
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub mod sound_session;
mod storage_error;
mod test_files;
mod test_phone;

use std::path::{Path, PathBuf};

use aratu_ui::{
    Headless, Reply, ask_outside, fact, set_test_clipboard, set_test_clipboard_image, step,
    test_clipboard,
};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(target_vendor = "apple")]
#[doc(hidden)]
pub use apple::{load_system_framework, text_of_framework};
pub use appointments::{Appointment, appointments, keep_appointments};
pub use awake::{is_kept_awake, keep_awake};
pub use contacts::{Contact, pick_contact, pick_contacts, pick_contacts_with};
pub use crash::{Crash, leave_crash, on_crash};
pub use directories::{cache_directory, data_directory, local_directory};
#[doc(hidden)]
pub use files::{ask_for_file, ask_for_files};
pub use files::{pick_file, pick_files, save_file};
pub use framework::{load_framework, load_framework_now};
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub use ios::{key_window, present};
pub use permission::{Permission, open_settings};
#[doc(hidden)]
pub use permission::{ServicePermission, request_permission};
pub use persisted::persisted;
pub use secret::secret;
#[doc(hidden)]
pub use sound::{
    Microphone, SoundNews, begin_call, end_call, is_in_call, set_microphone, tell_players_with,
    tell_recorder_with,
};
pub use storage_error::{StorageError, StorageErrorKind, on_storage_error};
pub use test_files::{
    open_files_with, opened_files, pick_files_with, save_files_with, saved_files, saved_photos,
};
#[doc(hidden)]
pub use test_phone::copy_photo;
pub use test_phone::{
    Shared, answer_requests_with, copied, copied_image, open_urls_with, opened, pick_photos_with,
    refuse_storage, reviews_requested, shared,
};

/// Opens an address in the browser, or in the app that has its scheme.
pub fn open_url(url: &str) {
    drop(open(url));
}

/// Opens an address as `open_url` does, and returns whether an app took it.
pub async fn try_open_url(url: &str) -> bool {
    open(url).await.unwrap_or(false)
}

fn open(url: &str) -> Reply<bool> {
    ask_outside("open a link", |sender| {
        if Headless::is_running() {
            sender.send(test_phone::open(url));
        } else {
            platform::open_url(url, sender);
        }
    })
}

/// Returns whether an app opens an address. Phones only tell it of the web, and of the schemes that
/// `opens` in `[package.metadata.aratu]` has.
pub fn can_open_url(url: &str) -> bool {
    if Headless::is_asked() {
        return test_phone::is_taken(url);
    }
    fact(|| format!("can open {url}"), || platform::can_open_url(url))
}

/// Shows a file of the app as the phone does, such as a letter, a table or a film: in Quick Look on an iPhone, and in
/// another app on Android and on a computer. Returns whether something shows it. A PDF can be in the app, by `pdf`.
pub async fn open_file(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref().to_owned();
    let is_shown = ask_outside("open a file", |sender| {
        if Headless::is_running() {
            sender.send(test_files::open(&path));
        } else {
            platform::open_file(&path, sender);
        }
    });
    is_shown.await.unwrap_or(false)
}

/// Lets the user send a text or a link to another app.
pub fn share(text: &str) {
    if Headless::is_running() {
        test_phone::share(Shared::Text(text.to_owned()));
    } else {
        platform::share_text(text);
    }
}

/// Lets the user send a file to another app. Android only shares those in the directories of the app.
pub fn share_file(path: impl AsRef<Path>) {
    if Headless::is_running() {
        test_phone::share(Shared::File(path.as_ref().to_owned()));
    } else {
        platform::share_file(path.as_ref());
    }
}

/// Asks the user to rate the app, at a moment when they are glad of it. Apple's systems show a dialog a
/// few times a year at most, and do not tell. Android opens the page of the app in its store.
pub fn request_review() {
    if Headless::is_running() {
        test_phone::request_review();
    } else {
        platform::request_review();
    }
}

/// Puts a text on the clipboard.
pub fn copy(text: &str) {
    if Headless::is_running() {
        set_test_clipboard(text, None);
    } else {
        platform::copy(text);
    }
}

/// Puts an image on the clipboard, from a file of the app.
pub fn copy_image(path: impl AsRef<Path>) {
    let path = path.as_ref();
    if Headless::is_running() {
        test_files::expect(path, "copy");
        set_test_clipboard_image(path.to_owned());
    } else {
        platform::copy_image(path);
    }
}

/// Returns the text on the clipboard, if there is one and the user allows it.
pub async fn paste() -> Option<String> {
    if Headless::is_asked() {
        return test_clipboard();
    }
    ask_outside("paste", platform::paste).await.flatten()
}

/// Adds a photo or a video to those of the user, from its file. Returns whether it is there: an iPhone
/// asks the user before the first one.
pub async fn save_to_photos(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref();
    if Headless::is_asked() {
        return test_files::add_to_photos(path).await;
    }
    let is_added = ask_outside("add to the photos", |sender| {
        platform::save_to_photos(path, sender);
    });
    is_added.await.unwrap_or(false)
}

/// Lets the user choose up to `limit` photos. They are copied to the cache directory.
pub async fn pick_photos(limit: usize) -> Vec<PathBuf> {
    if limit == 0 {
        return Vec::new();
    }
    let pick = |sender| platform::pick_photos(limit, sender);
    let pick = || async {
        if Headless::is_asked() {
            test_phone::pick(limit)
        } else {
            ask_for_files("pick photos", pick).await
        }
    };
    step(pick).await
}
