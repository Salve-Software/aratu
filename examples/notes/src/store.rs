//! The notes, kept on the disk: the one that was written in last is the first.

use aratu::system::persisted;
use aratu::{Memo, Signal, memo};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub(crate) id: u64,
    pub(crate) title: String,
    pub(crate) body: String,
}

impl Note {
    fn is_empty(&self) -> bool {
        self.title.is_empty() && self.body.is_empty()
    }

    fn has(&self, words: &str) -> bool {
        let is_in = |text: &str| text.to_lowercase().contains(words);
        is_in(&self.title) || is_in(&self.body)
    }
}

fn all() -> Signal<Vec<Note>> {
    persisted("notes", Vec::new())
}

// Without the one that is empty: it is being written, or the app was closed over it.
pub(crate) fn matching(search: Signal<String>) -> Memo<Vec<Note>> {
    let notes = all();
    memo(move || {
        let words = search.get().to_lowercase();
        let is_found = |note: &&Note| !note.is_empty() && note.has(&words);
        notes.with(|notes| notes.iter().filter(is_found).cloned().collect())
    })
}

pub(crate) fn find(id: u64) -> Option<Note> {
    all().with_untracked(|notes| notes.iter().find(|note| note.id == id).cloned())
}

pub(crate) fn add() -> u64 {
    let last = all().with_untracked(|notes| notes.iter().map(|note| note.id).max());
    let id = last.unwrap_or(0) + 1;
    edit(Note {
        id,
        ..Note::default()
    });
    id
}

pub(crate) fn edit(note: Note) {
    all().update(|notes| {
        notes.retain(|known| known.id != note.id);
        notes.insert(0, note);
    });
}

pub(crate) fn delete(id: u64) {
    all().update(|notes| notes.retain(|note| note.id != id));
}
