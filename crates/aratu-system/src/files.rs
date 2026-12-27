//! Files that the user picks for the app, and those of the app that they keep.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(target_vendor = "apple")]
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

#[cfg(target_vendor = "apple")]
use aratu_ui::ReplySender;
use aratu_ui::{Headless, reply};

use crate::{cache_directory, platform, test_files};

/// Lets the user pick a file, as `pick_files` does.
pub async fn pick_file(kinds: &[&str]) -> Option<PathBuf> {
    pick(kinds, false).await.into_iter().next()
}

/// Lets the user pick files, from the phone or a cloud, of any kind or of some: `"pdf"`, `"image/*"`. They
/// are copied to the cache directory, each under its own name.
pub async fn pick_files(kinds: &[&str]) -> Vec<PathBuf> {
    pick(kinds, true).await
}

async fn pick(kinds: &[&str], are_several: bool) -> Vec<PathBuf> {
    let (sender, files) = reply();
    if Headless::is_running() {
        sender.send(test_files::pick(kinds, are_several));
    } else {
        platform::pick_files(kinds, are_several, sender);
    }
    files.await.unwrap_or_default()
}

/// Lets the user keep a copy of a file of the app where they choose, by its name or another one. Returns
/// whether they did.
pub async fn save_file(path: impl AsRef<Path>) -> bool {
    let (sender, is_saved) = reply();
    if Headless::is_running() {
        sender.send(test_files::save(path.as_ref()));
    } else {
        platform::save_file(path.as_ref(), sender);
    }
    is_saved.await.unwrap_or(false)
}

pub(crate) fn directory() -> PathBuf {
    cache_directory().join("files")
}

// Each is in a folder of its own, so that two may have the same name.
pub(crate) fn place_for(name: &OsStr) -> io::Result<PathBuf> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let number = LAST.fetch_add(1, Ordering::Relaxed);
    let folder = format!("{}-{number}", time.unwrap_or_default().as_millis());
    let folder = directory().join(folder);
    fs::create_dir_all(&folder)?;
    Ok(folder.join(name))
}

// On a thread of its own, as a file may be larger than the memory.
#[cfg(target_vendor = "apple")]
pub(crate) fn take_all(
    files: Vec<PathBuf>,
    take: fn(&Path, &Path) -> io::Result<()>,
    sender: ReplySender<Vec<PathBuf>>,
) {
    let take = move |file: PathBuf| {
        let place = place_for(file.file_name().unwrap_or_default());
        let taken = place.and_then(|place| take(&file, &place).map(|()| place));
        let told = taken.inspect_err(|error| eprintln!("cannot copy {}: {error}", file.display()));
        told.ok()
    };
    thread::spawn(move || sender.send(files.into_iter().filter_map(take).collect()));
}
