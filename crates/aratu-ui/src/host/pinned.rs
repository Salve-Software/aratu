//! Sticky headers.

use aratu_layout::Axis;
use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;

use super::Host;
use super::another_item::Renewed;
use super::bindings::Binding;
use super::dynamic::DeferredWork;
use super::rows::{Rows, give_length, make_absolute};
use crate::element::{Element, column};

pub(super) struct PinnedHeader {
    pub(super) node: usize,
    pane: usize,
    index: Signal<usize>,
    pub(super) shows: usize,
    scope: Scope,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StickyRange {
    list: usize,
    top: f64,
    room: f64,
}

pub(super) fn pinned_copy(header: Element) -> Element {
    let mut copy = column().child(header).offset([0.0, 0.0]);
    copy.floats = true;
    copy
}

impl Rows {
    pub(super) fn take_pinned_past(&mut self, count: usize) -> Vec<(usize, Scope)> {
        let past = |pin: &mut PinnedHeader| pin.shows >= count;
        let past = self.pinned.extract_if(.., past);
        past.map(|pin| (pin.node, pin.scope)).collect()
    }
}

impl Host {
    pub(super) fn sticky_offset(&self, stick: StickyRange) -> Option<(f32, f32, f64)> {
        let list = &self.panes[stick.list];
        let (Some(rows), Some(node)) = (&list.rows, list.node) else {
            return None;
        };
        if list.way.axis != Axis::Vertical {
            return None;
        }
        let above = f64::from(self.nodes.frames[rows.spacer].y - self.nodes.frames[node].y);
        let pulled = list.overscroll();
        let top = list.way.scrolled + pulled - above + f64::from(list.way.content_insets[0]);
        let stuck = (top - stick.top).clamp(0.0, stick.room);
        let from = self.panes[list.parent].place.offset[1];
        Some((
            stuck as f32,
            from,
            stuck - (list.way.scrolled - list.way.base + pulled),
        ))
    }

    // Whether the header that stays at the top has its copy, once the list is scrolled so far.
    pub(super) fn has_header_at(&self, pane: usize, scrolled: f64) -> bool {
        let way = &self.panes[pane].way;
        let (Some(rows), Some([above, _])) =
            (&self.panes[pane].rows, self.start_and_room_of_rows(pane))
        else {
            return true;
        };
        let top = scrolled - above + f64::from(way.content_insets[0]);
        let first = rows.heights.visible(top, top, rows.gap).0;
        let heads = rows.headers.as_deref().unwrap_or_default();
        let before = heads.partition_point(|head| *head <= first);
        let head = before.checked_sub(1).map(|at| heads[at]);
        head.is_none_or(|head| rows.pinned.iter().any(|pin| pin.shows == head))
    }

    pub(super) fn update_pinned(
        &mut self,
        pane: usize,
        (first, last): (usize, usize),
        wanted: &mut Vec<DeferredWork>,
    ) {
        let owner = self.panes[pane].owner;
        let (base, scale) = (self.panes[pane].way.base, self.view.2);
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        let Some(heads) = rows.headers.clone() else {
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
                    let pin = &mut rows.pinned[slot];
                    pin.shows = *head;
                    self.lists.renewed.push(Renewed {
                        node: pin.node,
                        scope: pin.scope,
                    });
                    wanted.push(DeferredWork::Index(pin.index, *head));
                }
                None => wanted.push(DeferredWork::Row {
                    pane,
                    index: *head,
                    build: rows.build.clone(),
                    owner,
                    pinned: true,
                    comes_with_the_list: false,
                }),
            }
        }
        let gone: Vec<PinnedHeader> = free
            .iter()
            .rev()
            .map(|slot| rows.pinned.remove(*slot))
            .collect();
        let (gap, total) = (rows.gap, rows.heights.extent(rows.gap));
        let places: Vec<(usize, usize, StickyRange, f32, f32)> = rows
            .pinned
            .iter()
            .map(|pin| {
                let top = rows.heights.offset(pin.shows, rows.gap);
                let (lift, height) = rows.heights.place(pin.shows, gap, base, scale);
                let next = heads.partition_point(|head| *head <= pin.shows);
                let bottom = heads
                    .get(next)
                    .map_or(total, |next| rows.heights.offset(*next, gap));
                let room = (bottom - top - f64::from(height)).max(0.0);
                let stick = StickyRange {
                    list: pane,
                    top,
                    room,
                };
                (pin.node, pin.pane, stick, lift, height)
            })
            .collect();
        for pin in gone {
            self.lists.scratch.unpinned.push(pin.node);
            wanted.push(DeferredWork::Dispose(pin.scope));
        }
        for (node, own, stick, lift, height) in places {
            if self.panes[own].stick != Some(stick) {
                self.panes[own].stick = Some(stick);
                self.place_again(own);
            }
            self.place_row(node, lift, height);
        }
    }

    fn place_row(&mut self, node: usize, lift: f32, height: f32) {
        let header = self.nodes.tree.first_child(node).into_iter();
        for part in header.chain([node]) {
            self.set_length_along(part, Axis::Vertical, height);
        }
        let lift = [0.0, lift];
        if self.nodes.lifts[node] != lift {
            self.nodes.lifts[node] = lift;
            self.touch(node);
            self.pending.lifted = true;
        }
    }

    pub(super) fn add_pinned(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        index: Signal<usize>,
        shows: usize,
        scope: Scope,
    ) -> Vec<Binding> {
        let Some(rows) = &self.panes[pane].rows else {
            self.free_linked_drafts(node);
            return Vec::new();
        };
        let (base, scale) = (self.panes[pane].way.base, self.view.2);
        let (_, height) = rows.heights.place(shows, rows.gap, base, scale);
        let spacer = rows.spacer;
        self.restyle_draft(node, |style| {
            make_absolute(style, Axis::Vertical);
            give_length(style, Axis::Vertical, height);
        });
        if let Some(head) = self.nodes.tree.first_child(node) {
            self.restyle_draft(head, |style| give_length(style, Axis::Vertical, height));
        }
        self.panes.mounting = Some(scope);
        let bindings = self.mount_draft(scene, pane, node, Some(spacer));
        self.panes.mounting = None;
        let own = self
            .panes
            .moved
            .get(node)
            .expect("a copy moves in a pane of its own");
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.pinned.push(PinnedHeader {
                node,
                pane: own,
                index,
                shows,
                scope,
            });
            rows.pinned_for = None;
        }
        self.pending.layout = true;
        self.touch(node);
        bindings
    }
}
