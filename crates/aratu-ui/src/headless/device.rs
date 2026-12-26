//! What an app without a window has of its own: a folder, which goes with it, and how often it was
//! opened.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process};

use super::Headless;

thread_local! {
    static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static LAUNCHES: Cell<u32> = const { Cell::new(0) };
    static IS_PHONE: Cell<bool> = const { Cell::new(false) };
}

// The phone that a test opens an app on is one.
pub(crate) fn is_iphone() -> bool {
    cfg!(target_os = "ios") || !cfg!(target_os = "android") && IS_PHONE.get()
}

pub(super) fn set_phone(is_phone: bool) {
    IS_PHONE.set(is_phone);
}

/// Returns a number that changes each time that an app without a window is opened, for what is kept
/// between two launches.
pub fn launch_number() -> u32 {
    LAUNCHES.get()
}

pub(super) fn count_launch() {
    LAUNCHES.set(LAUNCHES.get() + 1);
}

// A database may be on its way to write one more file.
pub(super) fn wipe() {
    if let Some(folder) = FOLDER.take() {
        let is_gone = |_: &i32| fs::remove_dir_all(&folder).is_ok() || !folder.exists();
        let _is_left_to_the_system = !(0..5).any(|attempt| is_gone(&attempt));
    }
}

impl Headless {
    /// Returns the folder that stands for the disk of the phone, empty at first. The directories of
    /// `system` and the databases are in it, and it is deleted with the app.
    pub fn directory() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let make = || {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            env::temp_dir().join(format!("aratu-{}-{number}", process::id()))
        };
        FOLDER.with_borrow_mut(|folder| folder.get_or_insert_with(make).clone())
    }
}
