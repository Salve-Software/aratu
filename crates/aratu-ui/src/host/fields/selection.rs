//! What is selected in a field, which the app and the field write in one signal.

use aratu_reactive::Signal;

use super::field::Field;
use super::typing::{EditOutcome, Write};
use crate::host::{Host, with};
use crate::selection::Selection;

pub(crate) struct Tie {
    signal: Signal<Selection>,
    synced: Option<Selection>,
}

impl Tie {
    pub(super) fn says_something(&self) -> bool {
        let synced = self.synced.as_ref();
        synced.is_some_and(|synced| (synced.anchor, synced.caret) != (0, 0))
    }

    // What the app asked for counts again, as the text that is replaced may have had no room for it.
    pub(super) fn places_to_keep(&self, field: &Field) -> [usize; 2] {
        let now = [field.editing.anchor, field.editing.cursor];
        let synced = self.synced.as_ref();
        let asked = synced.map(|synced| [synced.anchor, synced.caret]);
        let asked = asked.filter(|asked| field.nearest_limits(*asked) == now);
        asked.unwrap_or(now)
    }
}

impl Field {
    fn chosen(&self) -> Selection {
        let caret = self.editing.cursor;
        let composing = if self.composing.is_empty() {
            self.marked.clone()
        } else {
            Some(caret..caret)
        };
        Selection {
            anchor: self.editing.anchor,
            caret,
            composing,
        }
    }

    fn nearest_limits(&self, places: [usize; 2]) -> [usize; 2] {
        places.map(|at| self.editing.nearest_limit(at))
    }

    pub(super) fn select_nearest(&mut self, places: [usize; 2]) {
        let [anchor, caret] = self.nearest_limits(places);
        self.select(anchor, caret);
    }

    fn commit_composition(&mut self) -> Option<Write> {
        let written = std::mem::take(&mut self.composing);
        if written.is_empty() {
            self.end_composition();
            return None;
        }
        let before = self.before();
        self.editing.insert(&written);
        self.end_composition();
        self.written_since(&before)
    }
}

impl Host {
    pub(super) fn tie_selection(&mut self, node: usize, signal: Option<Signal<Selection>>) {
        let before = self.fields.ties.remove(&node);
        let Some(signal) = signal else { return };
        let before = before.filter(|tie| tie.signal == signal);
        let synced = before.and_then(|tie| tie.synced);
        self.fields.ties.insert(node, Tie { signal, synced });
    }

    pub(crate) fn has_read_selection(&self, node: usize, now: &Selection) -> bool {
        let tie = self.fields.ties.get(&node);
        tie.is_some_and(|tie| tie.synced.as_ref() == Some(now))
    }

    pub(crate) fn follow_selection(&mut self, node: usize, wanted: Selection) -> EditOutcome {
        let tie = self.fields.ties.get_mut(&node);
        let Some((tie, field)) = tie.zip(self.fields.by_node.get_mut(&node)) else {
            return EditOutcome::default();
        };
        let now = field.chosen();
        let places = [wanted.anchor, wanted.caret];
        if places == [now.anchor, now.caret] {
            tie.synced = Some(now);
            return EditOutcome::default();
        }
        tie.synced = Some(wanted);
        let before = field.editing.text.len();
        let write = field.commit_composition();
        let more = field.editing.text.len() - before;
        let after = |at: usize| at.saturating_add(more);
        field.select_nearest(places.map(|at| if at < now.caret { at } else { after(at) }));
        if field.chosen() == now {
            return EditOutcome::default();
        }
        if !self.fields.handles.is_held() {
            self.hide_handles();
        }
        if self.fields.focused == Some(node) {
            self.show_edit(node);
        } else {
            self.show_field(node);
        }
        EditOutcome::writing(write)
    }

    fn changed_selections(&mut self) -> Vec<(Signal<Selection>, Selection)> {
        let fields = &self.fields.by_node;
        let ties = self.fields.ties.iter_mut();
        let changed = ties.filter_map(|(node, tie)| {
            let now = fields.get(node)?.chosen();
            if tie.synced.as_ref() == Some(&now) {
                return None;
            }
            tie.synced = Some(now.clone());
            Some((tie.signal, now))
        });
        changed.collect()
    }
}

pub(crate) fn tell_selections() -> bool {
    let mut changed = with(Host::changed_selections);
    changed.retain(|(signal, _)| signal.is_alive());
    let has_changed = !changed.is_empty();
    for (signal, selection) in changed {
        signal.set(selection);
    }
    has_changed
}
