//! Headers that stay at the top of their list while their section is there, until the next one.

use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;
use taffy::prelude::{TaffyAuto, length};

use super::{Axis, Binding, Elastic, Host, Wanted};
use crate::element::{Element, Prop, column};

/// A copy of a head of a list, in a pane of its own above the rows, which stays at the top.
pub(super) struct Pinned {
    pub(super) node: usize,
    pane: usize,
    index: Signal<usize>,
    pub(super) shows: usize,
    scope: Scope,
}

/// Where a copy of a head starts down its list, and how much further it may go to stay at the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stick {
    list: usize,
    top: f64,
    room: f64,
}

impl Host {
    /// Where the copy of a head goes as its list is now: how far it is stuck down the list, and
    /// its place from where the list is in what holds it, worked out whole so it stands still.
    pub(super) fn stuck(&self, stick: Stick) -> Option<(f32, f32, f64)> {
        let list = &self.panes[stick.list];
        let (Some(rows), Some(node)) = (&list.rows, list.node) else {
            return None;
        };
        if list.axis != Axis::Vertical {
            return None;
        }
        let above = f64::from(self.frames[rows.spacer].y - self.frames[node].y);
        let pulled = list.elastic.as_ref().map_or(0.0, Elastic::offset);
        let top = list.scrolled + pulled - above;
        let stuck = (top - stick.top).clamp(0.0, stick.room);
        let from = self.panes[list.parent].shift[1];
        Some((
            stuck as f32,
            from,
            stuck - (list.scrolled - list.base + pulled),
        ))
    }

    /// Copies the heads of the rows at a list's top from `first` to `last`; lets go of the others.
    pub(super) fn settle_pins(
        &mut self,
        pane: usize,
        (first, last): (usize, usize),
        wanted: &mut Vec<Wanted>,
    ) {
        let owner = self.panes[pane].owner;
        let base = self.panes[pane].base;
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        let Some(heads) = rows.heads.clone() else {
            return;
        };
        if rows.pinned_for.replace((first, last, base)) == Some((first, last, base)) {
            return;
        }
        let from = heads
            .partition_point(|head| *head <= first)
            .saturating_sub(1);
        let to = heads.partition_point(|head| *head <= last).max(from + 1);
        let shown = &heads[from..to.min(heads.len())];
        let mut copied = vec![false; shown.len()];
        let mut free = Vec::new();
        for (slot, pin) in rows.pinned.iter().enumerate() {
            match shown.binary_search(&pin.shows) {
                Ok(at) if !copied[at] => copied[at] = true,
                _ => free.push(slot),
            }
        }
        for (at, head) in shown.iter().enumerate() {
            if copied[at] {
                continue;
            }
            match free.pop() {
                Some(slot) => {
                    rows.pinned[slot].shows = *head;
                    wanted.push(Wanted::Index(rows.pinned[slot].index, *head));
                }
                None => wanted.push(Wanted::Row {
                    pane,
                    index: *head,
                    build: rows.build.clone(),
                    owner,
                    pinned: true,
                }),
            }
        }
        free.sort_unstable();
        let gone: Vec<Pinned> = free
            .iter()
            .rev()
            .map(|slot| rows.pinned.remove(*slot))
            .collect();
        let (gap, total) = (rows.gap, rows.heights.extent(rows.gap));
        let places: Vec<(usize, usize, Stick, f32, f32)> = rows
            .pinned
            .iter()
            .map(|pin| {
                let top = rows.heights.offset(pin.shows, rows.gap);
                let height = rows.heights.height(pin.shows);
                let next = heads.partition_point(|head| *head <= pin.shows);
                let bottom = heads
                    .get(next)
                    .map_or(total, |next| rows.heights.offset(*next, gap));
                let room = (bottom - top - f64::from(height)).max(0.0);
                let stick = Stick {
                    list: pane,
                    top,
                    room,
                };
                (pin.node, pin.pane, stick, (top - base) as f32, height)
            })
            .collect();
        if !gone.is_empty() {
            self.relink(pane);
        }
        for pin in gone {
            self.row_scratch.unpinned.push(pin.node);
            wanted.push(Wanted::Leave(pin.scope));
        }
        for (node, own, stick, lift, height) in places {
            if self.panes[own].stick != Some(stick) {
                self.panes[own].stick = Some(stick);
                self.scroll_dirty = true;
            }
            self.lift_to(node, lift, height);
        }
    }

    /// Puts a node of a list at a height down it, with a height of its own.
    fn lift_to(&mut self, node: usize, lift: f32, height: f32) {
        let mut style = self.layout_style(node);
        if style.size.height != length(height) {
            style.size.height = length(height);
            self.set_layout_style(node, style);
        }
        if self.lifts[node] != lift {
            self.lifts[node] = lift;
            self.touch(node);
            self.lifted = true;
        }
    }

    /// Mounts a copy of a head of a list, in a pane of its own above the rows, showing `shows`.
    pub(super) fn add_pin(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        mut head: Element,
        index: Signal<usize>,
        shows: usize,
        scope: Scope,
    ) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(rows) = &self.panes[pane].rows else {
            return bindings;
        };
        let (spacer, height) = (rows.spacer, rows.heights.height(shows));
        head.layout.size.height = length(height);
        let mut copy = column().child(head);
        copy.overlay = true;
        copy.offset = Some(Prop::Fixed([0.0, 0.0]));
        copy.layout.position = taffy::Position::Absolute;
        copy.layout.inset = taffy::Rect {
            left: length(0.0),
            right: length(0.0),
            top: length(0.0),
            bottom: TaffyAuto::AUTO,
        };
        copy.layout.size.height = length(height);
        self.mounting = Some(scope);
        let node = self.add(scene, pane, copy, Some(spacer), &mut bindings);
        self.mounting = None;
        self.tree
            .add_child(self.layout_nodes[spacer], self.layout_nodes[node])
            .expect("both are nodes of this tree");
        let own = self.moved_of[node].expect("a copy moves in a pane of its own");
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.pinned.push(Pinned {
                node,
                pane: own,
                index,
                shows,
                scope,
            });
            rows.pinned_for = None;
        }
        self.relink(pane);
        self.layout_dirty = true;
        self.touch(node);
        bindings
    }

    /// Hangs a list's rows from its spacer, and after them the copies of its heads.
    pub(super) fn relink(&mut self, pane: usize) {
        let Some(rows) = &self.panes[pane].rows else {
            return;
        };
        let rows_then_copies = rows.mounted.iter().map(|row| row.node);
        let nodes: Vec<usize> = rows_then_copies
            .chain(rows.pinned.iter().map(|pin| pin.node))
            .collect();
        let spacer = rows.spacer;
        let mut next = None;
        for node in nodes.into_iter().rev() {
            self.next_sibling[node] = next;
            next = Some(node);
        }
        self.first_child[spacer] = next;
    }
}
