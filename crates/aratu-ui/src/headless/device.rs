//! The phone of an app without a window: a folder, which goes with it, a clipboard, what other crates
//! keep of it, and how often the app was opened.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use std::{env, fs, process};

use super::Headless;
use crate::of_tests::OfTests;
use crate::system::{System, system};
use crate::{background, clock, timer};

const LONGEST_WRITE: Duration = Duration::from_secs(5);

pub(crate) type Folder = Arc<OnceLock<PathBuf>>;

enum Copied {
    Text { plain: String, html: Option<String> },
    Image(PathBuf),
}

static IS_ANY_DISK_SLOW: OfTests = OfTests::new();

thread_local! {
    static FOLDER: RefCell<Folder> = RefCell::default();
    static IS_AT_WORK: Cell<bool> = const { Cell::new(false) };
    static LAUNCHES: Cell<u32> = const { Cell::new(0) };
    static IS_PHONE: Cell<bool> = const { Cell::new(false) };
    static CLIPBOARD: RefCell<Option<Copied>> = const { RefCell::new(None) };
    static KEPT: RefCell<Vec<Box<dyn Any>>> = const { RefCell::new(Vec::new()) };
    static HAS_SLOW_DISK: Cell<bool> = const { Cell::new(false) };
}

// The phone that a test opens an app on is one.
pub(crate) fn is_iphone() -> bool {
    match system() {
        System::Iphone => true,
        System::Android => false,
        System::Desktop => IS_PHONE.get(),
    }
}

pub(super) fn set_phone(is_phone: bool) {
    IS_PHONE.set(is_phone);
}

/// Returns a number that changes each time that an app without a window is opened, for what is kept
/// between two launches.
pub fn launch_number() -> u32 {
    LAUNCHES.get()
}

/// Gives what a crate keeps of the phone of a headless app, which is the default on each new phone.
pub fn on_test_phone<T: Default + 'static, R>(f: impl FnOnce(&mut T) -> R) -> R {
    KEPT.with_borrow_mut(|kept| {
        let known = kept.iter().position(|one| one.is::<T>());
        let at = known.unwrap_or_else(|| {
            kept.push(Box::new(T::default()));
            kept.len() - 1
        });
        f(kept[at].downcast_mut().expect("found by its type"))
    })
}

/// Returns the folder that stands for the disk, if this thread has an app without a window or works for one.
pub fn folder_of_test() -> Option<PathBuf> {
    has_disk_of_test().then(Headless::directory)
}

fn has_disk_of_test() -> bool {
    Headless::is_running() || clock::is_ever_of_test() && IS_AT_WORK.get()
}

pub(crate) fn folder_of_app() -> Option<Folder> {
    has_disk_of_test().then(|| FOLDER.with_borrow(Arc::clone))
}

pub(crate) fn set_folder_for_work(folder: Option<Folder>) {
    if clock::is_ever_of_test() {
        IS_AT_WORK.set(folder.is_some());
        FOLDER.set(folder.unwrap_or_default());
    }
}

/// Returns whether what a headless app reads from the disk comes later than the first frame.
pub fn has_slow_disk() -> bool {
    IS_ANY_DISK_SLOW.is_on() && HAS_SLOW_DISK.get()
}

pub(crate) fn hold_back() -> Option<Receiver<()>> {
    has_slow_disk().then(|| {
        let (until_dropped, held_back) = channel();
        timer::at(clock::now(), move || drop(until_dropped));
        held_back
    })
}

/// Returns the text on the clipboard of the phone of a headless app.
pub fn test_clipboard() -> Option<String> {
    CLIPBOARD.with_borrow(|copied| match copied {
        Some(Copied::Text { plain, .. }) => Some(plain.clone()),
        _ => None,
    })
}

/// Returns the text on the clipboard of the phone of a headless app as HTML, if it has styles.
pub fn test_clipboard_html() -> Option<String> {
    CLIPBOARD.with_borrow(|copied| match copied {
        Some(Copied::Text { html, .. }) => html.clone(),
        _ => None,
    })
}

/// Puts a text on the clipboard of the phone of a headless app, and the same as HTML if it has styles.
pub fn set_test_clipboard(text: &str, html: Option<&str>) {
    CLIPBOARD.set(Some(Copied::Text {
        plain: text.to_owned(),
        html: html.map(str::to_owned),
    }));
}

/// Returns the file of the image on the clipboard of the phone of a headless app.
pub fn test_clipboard_image() -> Option<PathBuf> {
    CLIPBOARD.with_borrow(|copied| match copied {
        Some(Copied::Image(file)) => Some(file.clone()),
        _ => None,
    })
}

/// Puts the image of a file on the clipboard of the phone of a headless app.
pub fn set_test_clipboard_image(file: PathBuf) {
    CLIPBOARD.set(Some(Copied::Image(file)));
}

pub(super) fn begin_new_phone() {
    let gone = (CLIPBOARD.take(), KEPT.take());
    drop(gone);
}

pub(super) fn count_launch() {
    LAUNCHES.set(LAUNCHES.get() + 1);
}

// A database may be on its way to write one more file.
pub(super) fn wipe() {
    if let Some(folder) = FOLDER.take().get() {
        background::wait_until_done(LONGEST_WRITE);
        let is_gone = |_: &i32| fs::remove_dir_all(folder).is_ok() || !folder.exists();
        let _is_left_to_the_system = !(0..5).any(|attempt| is_gone(&attempt));
    }
}

impl Headless {
    /// Has what a `FirstAnswer` waits for come after the first frame, as on a phone with a slow disk, in the apps that
    /// this thread opens from then on.
    pub fn set_slow_disk(is_slow: bool) {
        IS_ANY_DISK_SLOW.turn_on();
        HAS_SLOW_DISK.set(is_slow);
    }

    /// Returns the folder that stands for the disk of the phone, empty at first. The directories of
    /// `system` and the databases are in it, and it is deleted with the app.
    pub fn directory() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let make = || {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            env::temp_dir().join(format!("aratu-{}-{number}", process::id()))
        };
        FOLDER.with_borrow(|folder| folder.get_or_init(make).clone())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use crate::{background, column, spawn};

    #[test]
    fn the_folder_is_there_until_all_is_written() {
        let (sender, written) = channel();
        let app = Headless::new(100.0, 100.0, 1.0, move || {
            let folder = Headless::directory();
            fs::create_dir_all(&folder).expect("a folder");
            let write = move || {
                std::thread::sleep(Duration::from_millis(50));
                sender.send(fs::write(folder.join("tide.txt"), "low at six").is_ok())
            };
            spawn(async move { background(write).await.expect("a test that waits") });
            column()
        });
        let folder = Headless::directory();
        std::thread::sleep(Duration::from_millis(10));
        drop(app);
        assert_eq!(written.recv(), Ok(true), "the folder was gone first");
        assert!(!folder.exists());
    }
}
