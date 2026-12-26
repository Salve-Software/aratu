//! A row that stays where the app says while all around it changes, until the content is scrolled.

use aratu_reactive::untrack;

use super::rows::Rows;
use super::{Host, read, with};
use crate::element::lists::{Anchor, Keys};

#[derive(Default)]
pub(super) struct RowAnchor {
    asked: Option<Anchor>,
    taken: Option<Taken>,
    held: Option<Held>,
}

// The app asks again for a row that the user scrolled away from when its index changes.
#[derive(Clone, Copy, PartialEq)]
struct Taken {
    row: RowName,
    at: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum RowName {
    Key(u64),
    Index(usize),
}

enum Asked {
    Row(Option<Keys>, usize),
    Later,
    Nothing,
}

#[derive(Clone, Copy)]
struct Held {
    row: Option<usize>,
    at: f32,
    scrolled: Option<f64>,
}

impl RowAnchor {
    pub(super) fn shift(&mut self, by: f64) {
        if let Some(Held { scrolled, .. }) = &mut self.held {
            *scrolled = scrolled.map(|scrolled| scrolled + by);
        }
    }
}

impl Rows {
    pub(super) fn move_anchor(&mut self, found: &[Option<usize>]) {
        let Some(held) = &mut self.anchor.held else {
            return;
        };
        let mut mounted = self.mounted.iter().zip(found);
        let own = mounted.find(|(row, _)| Some(row.shown_index) == held.row);
        if let Some((_, found)) = own {
            held.row = *found;
        }
    }

    fn take_anchor(&mut self, key: Option<u64>) -> bool {
        let Some(Anchor { row, at }) = self.anchor.asked else {
            return false;
        };
        let name = key.map_or(RowName::Index(row), RowName::Key);
        let is_known = self.anchor.taken == Some(Taken { row: name, at });
        let scrolled = match &self.anchor.held {
            Some(held) if is_known => held.scrolled,
            None if is_known => return false,
            _ => None,
        };
        self.anchor.taken = Some(Taken { row: name, at });
        self.anchor.held = Some(Held {
            row: Some(row),
            at,
            scrolled,
        });
        !is_known
    }
}

impl Host {
    pub(super) fn ask_anchor(&mut self, index: usize, anchor: Option<Anchor>) {
        let Some(rows) = &mut self.panes[index].rows else {
            return;
        };
        let Some(asked) = anchor else {
            rows.anchor = RowAnchor::default();
            return;
        };
        rows.anchor.asked = Some(asked);
        if !self.lists.anchored.contains(&index) {
            self.lists.anchored.push(index);
            self.pending.scroll = true;
        }
    }

    fn asked_row(&self, index: usize) -> Asked {
        let Some(rows) = &self.panes[index].rows else {
            return Asked::Nothing;
        };
        match rows.anchor.asked {
            None => Asked::Nothing,
            Some(Anchor { row, .. }) if row < rows.heights.count() => {
                Asked::Row(rows.keys.clone(), row)
            }
            Some(_) => Asked::Later,
        }
    }

    fn take_anchor(&mut self, index: usize, key: Option<u64>) {
        let pane = &mut self.panes[index];
        let rows = pane.rows.as_mut();
        if rows.is_some_and(|rows| rows.take_anchor(key)) {
            pane.way.stop();
        }
        self.pending.scroll = true;
    }

    pub(super) fn hold_row(&mut self, index: usize, node: usize) -> bool {
        let Some((held, row)) = self.held_row(index) else {
            return false;
        };
        let Some(to) = self.offset_for(index, node, row, held.at) else {
            return false;
        };
        let pane = &mut self.panes[index];
        let to = pane.way.travel.clamp(to);
        pane.way.scrolled = to;
        if let Some(rows) = &mut pane.rows {
            let scrolled = Some(to);
            rows.anchor.held = Some(Held { scrolled, ..held });
        }
        self.note_whether_at_end(index, node);
        true
    }

    fn held_row(&mut self, index: usize) -> Option<(Held, usize)> {
        let held = self.panes[index].rows.as_ref()?.anchor.held?;
        let now = self.panes[index].way.scrolled;
        let is_let_go = |scrolled: f64| scrolled != now || self.is_dragged(index);
        let row = held.row.filter(|_| !held.scrolled.is_some_and(is_let_go));
        let is_asked_again = self.lists.anchored.contains(&index);
        if row.is_none()
            && !is_asked_again
            && let Some(rows) = &mut self.panes[index].rows
        {
            rows.anchor.held = None;
        }
        row.map(|row| (held, row))
    }

    fn offset_for(&self, index: usize, node: usize, row: usize, at: f32) -> Option<f64> {
        let pane = &self.panes[index];
        let rows = pane.rows.as_ref()?;
        let [left, top, right, bottom] = self.nodes.tree.padding(node);
        let before = pane.way.axis.component(left, top);
        let after = pane.way.axis.component(right, bottom);
        let room = self.open_view(index, &pane.way) - before - after;
        if room <= 0.0 || row >= rows.heights.count() {
            return None;
        }
        let [left, top, ..] = self.nodes.tree.rect(rows.spacer);
        let above = f64::from(pane.way.axis.component(left, top));
        let start = above + rows.heights.offset(row, rows.gap);
        let free = room - rows.heights.height(row);
        let covered = pane.way.content_insets[0] + before;
        Some(start - f64::from(covered + free * at))
    }
}

// An anchor may be of rows that come with it, whichever of both changes first.
pub(super) fn take_anchors() {
    for pane in with(|host| std::mem::take(&mut host.lists.anchored)) {
        let key = match read(|host| host.asked_row(pane)) {
            Asked::Row(keys, row) => keys.map(|keys| untrack(|| keys(row))),
            Asked::Nothing => continue,
            Asked::Later => {
                with(|host| host.lists.anchored.push(pane));
                continue;
            }
        };
        with(|host| host.take_anchor(pane, key));
    }
}
