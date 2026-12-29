//! What an app that is taped finds: the files in its folders, and what the system answers its work. The
//! threads that work for it look there too.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustc_hash::FxHashMap;

use super::private;

pub(super) enum Finding {
    OldFile(String, Vec<u8>),
    NewFile(String, Vec<u8>),
    LeftOut(String),
    Answer(Answer),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    pub(crate) work: u64,
    pub(crate) question: String,
    pub(crate) json: Vec<u8>,
}

#[derive(Default)]
struct Found {
    untold: Vec<Finding>,
    room: usize,
    answers: FxHashMap<String, Vec<u8>>,
}

#[derive(Default)]
pub(super) struct Findings {
    folders: Mutex<Vec<(String, PathBuf)>>,
    found: Mutex<Found>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn size_of(file: &Path) -> usize {
    fs::metadata(file).map_or(0, |about| about.len() as usize)
}

// The answers of servers, with the whole addresses and headers that were asked for. They are in the cache
// directory, beside the files of the app.
fn is_kept_by_the_system(name: &OsStr) -> bool {
    const NAMES: [&str; 5] = [
        "fsCachedData",
        "http",
        "http-engine",
        "org.chromium.android_webview",
        "WebView",
    ];
    let name = name.to_string_lossy();
    let is_of_apple = ["com.apple.", "Cache.db"].map(|start| name.starts_with(start));
    is_of_apple.contains(&true) || NAMES.contains(&&*name)
}

fn files_in(directory: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    for entry in entries.filter(|entry| !is_kept_by_the_system(&entry.file_name())) {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files_in(&path, found),
            Ok(kind) if kind.is_file() => found.push(path),
            _ => {}
        }
    }
}

impl Findings {
    pub(super) fn begin(&self, room: usize) {
        *lock(&self.found) = Found {
            room,
            ..Found::default()
        };
    }

    pub(super) fn take(&self) -> Vec<Finding> {
        std::mem::take(&mut lock(&self.found).untold)
    }

    // Another thread that wants to write there waits until all is read.
    pub(super) fn note_folder(&self, kind: &str, folder: &Path) {
        let mut folders = lock(&self.folders);
        if !folders.iter().any(|(known, _)| known == kind) {
            folders.push((kind.to_owned(), folder.to_owned()));
            self.look_into(kind, folder);
        }
    }

    pub(super) fn look_again(&self) {
        for (kind, folder) in &*lock(&self.folders) {
            self.look_into(kind, folder);
        }
    }

    fn look_into(&self, kind: &str, folder: &Path) {
        let mut files = Vec::new();
        files_in(folder, &mut files);
        files.sort_by_cached_key(|file| (size_of(file), file.clone()));
        self.note(kind, folder, &files, Finding::OldFile);
    }

    pub(super) fn note_files(&self, kind: &str, folder: &Path, files: &[PathBuf]) {
        self.note(kind, folder, files, Finding::NewFile);
    }

    fn note(
        &self,
        kind: &str,
        folder: &Path,
        files: &[PathBuf],
        found_as: fn(String, Vec<u8>) -> Finding,
    ) {
        for file in files {
            let name = file.strip_prefix(folder).unwrap_or(file);
            let name = format!("{kind}/{}", name.display());
            let size = size_of(file);
            let has_room = size <= lock(&self.found).room;
            let content = has_room.then(|| fs::read(file).ok()).flatten();
            let mut found = lock(&self.found);
            found.room -= content.as_ref().map_or(0, Vec::len).min(found.room);
            found.untold.push(match content {
                Some(content) => found_as(name, private::file(&content).into_owned()),
                None => Finding::LeftOut(format!("{name}, {size} bytes")),
            });
        }
    }

    pub(super) fn note_answer(&self, answer: Answer) {
        let mut found = lock(&self.found);
        if found.answers.get(&answer.question) != Some(&answer.json) {
            let (question, json) = (answer.question.clone(), answer.json.clone());
            found.answers.insert(question, json);
            found.untold.push(Finding::Answer(answer));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_system_keeps_of_servers_is_left_out() {
        let folder = std::env::temp_dir().join(format!("aratu-findings-{}", std::process::id()));
        let own = ["photos/boat.jpg", "https/notes.txt"];
        let of_the_system = [
            "Cache.db-wal",
            "dev.aratu.boats/fsCachedData/7",
            "com.apple.metal/shaders",
            "http/journal",
            "http-engine/7",
        ];
        for file in own.iter().chain(&of_the_system) {
            let file = folder.join(file);
            fs::create_dir_all(file.parent().expect("a folder")).expect("room on the disk");
            fs::write(file, "7").expect("room on the disk");
        }
        let mut found = Vec::new();
        files_in(&folder, &mut found);
        found.sort();
        assert_eq!(found, [folder.join(own[1]), folder.join(own[0])]);
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
