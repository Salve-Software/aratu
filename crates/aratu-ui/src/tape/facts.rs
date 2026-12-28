//! What an app finds out by itself: the answers of the system, and what is in its folders.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::findings::Findings;
use super::{at_work, is_on, playing, recording, with};

/// Asks the system something whose answer is kept on the tape, by the question.
#[doc(hidden)]
pub fn fact<T: Serialize + DeserializeOwned>(
    question: impl FnOnce() -> String,
    ask: impl FnOnce() -> T,
) -> T {
    if !is_on() {
        return at_work::fact(question, ask);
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
        count.map_or_else(
            || at_work::numbered(kind),
            |count| format!("{kind} {count}"),
        )
    };
    fact(numbered, ask)
}

/// Returns what the app finds out by itself, such as a random number, the time of `SystemTime::now()` or a file
/// outside of its folder. A session that is played again has the same then.
pub fn from_outside<T: Serialize + DeserializeOwned>(ask: impl FnOnce() -> T) -> T {
    fact_of_now("from outside", ask)
}

fn findings() -> Option<Arc<Findings>> {
    recording(|recorder| Arc::clone(&recorder.findings)).or_else(at_work::findings)
}

/// Tapes what is in a folder of the app, before the app reads or writes there for the first time.
#[doc(hidden)]
pub fn note_folder(kind: &str, folder: &Path) {
    if let Some(findings) = findings() {
        findings.note_folder(kind, folder);
    }
}

/// Tapes files that came into a folder of the app from outside, as far as there is room for them.
#[doc(hidden)]
pub fn note_files(kind: &str, folder: &Path, files: &[PathBuf]) {
    if let Some(findings) = findings() {
        findings.note_files(kind, folder, files);
    }
}
