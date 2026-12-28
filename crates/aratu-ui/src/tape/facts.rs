//! What an app finds out by itself: the answers of the system, and what is in its folders.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{is_on, playing, recording, with};

/// Asks the system something whose answer is kept on the tape, by the question.
#[doc(hidden)]
pub fn fact<T: Serialize + DeserializeOwned>(
    question: impl FnOnce() -> String,
    ask: impl FnOnce() -> T,
) -> T {
    if !is_on() {
        return ask();
    }
    let question = question();
    let known = playing(|player| player.facts.get(&question).cloned());
    match known {
        Some(Some(answer)) => serde_json::from_slice(&answer).unwrap_or_else(|_| ask()),
        Some(None) => ask(),
        None => {
            let answer = ask();
            if let Ok(json) = serde_json::to_vec(&answer) {
                recording(|recorder| recorder.teller.fact(question, json));
            }
            answer
        }
    }
}

/// Does as `fact`, for what has another answer each time.
#[doc(hidden)]
pub fn fact_of_now<T: Serialize + DeserializeOwned>(
    kind: &'static str,
    ask: impl FnOnce() -> T,
) -> T {
    let numbered = || {
        let count = with(|running| {
            let count = running.asked.entry(kind).or_default();
            *count += 1;
            *count
        });
        format!("{kind} {}", count.unwrap_or_default())
    };
    fact(numbered, ask)
}

fn size_of(file: &Path) -> usize {
    fs::metadata(file).map_or(0, |about| about.len() as usize)
}

fn files_in(directory: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    for entry in entries {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files_in(&path, found),
            Ok(kind) if kind.is_file() => found.push(path),
            _ => {}
        }
    }
}

/// Returns what the app finds out by itself, such as a random number, the time of `SystemTime::now()` or a file
/// outside of its folder. A session that is played again has the same then.
pub fn from_outside<T: Serialize + DeserializeOwned>(ask: impl FnOnce() -> T) -> T {
    fact_of_now("from outside", ask)
}

/// Tapes what is in a folder of the app, before the app reads or writes there for the first time.
#[doc(hidden)]
pub fn note_folder(kind: &str, folder: &Path) {
    let is_new = recording(|recorder| {
        let is_new = !recorder.folders.iter().any(|(known, _)| known == kind);
        let new = is_new.then(|| (kind.to_owned(), folder.to_owned()));
        recorder.folders.extend(new);
        is_new
    });
    if is_new == Some(true) {
        let mut files = Vec::new();
        files_in(folder, &mut files);
        files.sort_by_cached_key(|file| (size_of(file), file.clone()));
        note_files(kind, folder, &files);
    }
}

/// Tapes files that came into a folder of the app from outside, as far as there is room for them.
#[doc(hidden)]
pub fn note_files(kind: &str, folder: &Path, files: &[PathBuf]) {
    let Some(mut room) = recording(|recorder| recorder.taping.most_of_files) else {
        return;
    };
    for file in files {
        let name = file.strip_prefix(folder).unwrap_or(file);
        let name = format!("{kind}/{}", name.display());
        let size = size_of(file);
        let content = (size <= room).then(|| fs::read(file).ok()).flatten();
        recording(|recorder| match content {
            Some(content) => {
                room = room.saturating_sub(content.len());
                recorder.teller.file(&name, &content);
            }
            None => (recorder.teller).left_out(&format!("{name}, {size} bytes")),
        });
    }
    recording(|recorder| recorder.taping.most_of_files = room);
}
