//! Files that the user picks for the app, and those of the app that they keep.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(target_vendor = "apple")]
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use aratu_ui::{
    Headless, ReplySender, Written, ask_outside, ask_outside_as, is_taped, note_files, step,
};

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
    let pick = |sender: ReplySender<Vec<PathBuf>>| {
        if Headless::is_running() {
            sender.send(test_files::pick(kinds, are_several));
        } else {
            platform::pick_files(kinds, are_several, sender);
        }
    };
    step(|| ask_for_files("pick files", pick)).await
}

/// Lets the user keep a copy of a file of the app where they choose, by its name or another one. Returns
/// whether they did.
pub async fn save_file(path: impl AsRef<Path>) -> bool {
    let save = |sender: ReplySender<bool>| {
        if Headless::is_running() {
            sender.send(test_files::save(path.as_ref()));
        } else {
            platform::save_file(path.as_ref(), sender);
        }
    };
    step(|| async { ask_outside("save a file", save).await.unwrap_or(false) }).await
}

fn names_in_the_folder_of_the_app(files: &[PathBuf]) -> Vec<u8> {
    let folder = cache_directory();
    let names = files.iter();
    let names = names.map(|file| file.strip_prefix(&folder).unwrap_or(file));
    let names: Vec<&Path> = names.collect();
    serde_json::to_vec(&names).unwrap_or_default()
}

fn files_named(told: &[u8]) -> Option<Vec<PathBuf>> {
    let names: Vec<PathBuf> = serde_json::from_slice(told).ok()?;
    let folder = cache_directory();
    Some(names.into_iter().map(|name| folder.join(name)).collect())
}

fn note(files: &[PathBuf]) {
    if is_taped() {
        note_files("cache", &cache_directory(), files);
    }
}

/// Asks for files that the system puts in the cache directory.
#[doc(hidden)]
pub async fn ask_for_files(
    name: &str,
    ask: impl FnOnce(ReplySender<Vec<PathBuf>>),
) -> Vec<PathBuf> {
    let written = Written {
        write: |files: &Vec<PathBuf>| names_in_the_folder_of_the_app(files),
        read: files_named,
    };
    let files = ask_outside_as(name, written, ask).await.unwrap_or_default();
    note(&files);
    files
}

/// Asks for a file that the system puts in the cache directory.
#[doc(hidden)]
pub async fn ask_for_file(
    name: &str,
    ask: impl FnOnce(ReplySender<Option<PathBuf>>),
) -> Option<PathBuf> {
    let written = Written {
        write: |file: &Option<PathBuf>| names_in_the_folder_of_the_app(file.as_slice()),
        read: |told| files_named(told).map(|files| files.into_iter().next()),
    };
    let file = ask_outside_as(name, written, ask).await.flatten();
    note(file.as_slice());
    file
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
