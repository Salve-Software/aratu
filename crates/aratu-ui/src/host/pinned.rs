//! Sticky headers.

use aratu_layout::Axis;
use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;

use super::another_item::Renewed;
use super::bindings::Binding;
use super::coordinates::to_edge;
use super::dynamic::DeferredWork;
use super::keyed_rows::{KeyUpdate, find_keys};
use super::rows::{Rows, give_length, make_absolute};
use super::{Host, read, with};
use crate::element::lists::Keys;
use crate::element::{Element, column};

type AddRow = fn(&mut Host, &mut Scene, usize, usize, Signal<usize>, usize, Scope) -> Vec<Binding>;

// What a list does for headers that stay at its top. Only one that has some names it, so that an app
// without them has none of it.
pub(crate) struct Sticky {
    pub(super) update: fn(&mut Host, usize, [f64; 2], &mut Vec<DeferredWork>),
    pub(super) copy: fn(Element) -> Element,
    pub(super) add: AddRow,
    pub(super) follow_keys: fn(usize, usize, &Keys, &mut KeyUpdate),
    pub(super) take_past: fn(&mut Rows, usize) -> Vec<(usize, Scope)>,
    pub(super) tell_ends_of_copies: fn(&Host, usize, &mut Vec<(usize, f32)>),
    pub(super) has_copy_at: fn(&Host, usize, f64) -> bool,
    pub(super) hold: fn(&mut Host, usize, StickyRange, (f32, bool)),
}

impl Sticky {
    pub(crate) const OF_HEADERS: Self = Self {
        update: Host::update_pinned,
        copy: pinned_copy,
        add: Host::add_pinned,
        follow_keys: move_copies_by_key,
        take_past: Rows::take_pinned_past,
        tell_ends_of_copies: Host::tell_ends_of_copies,
        has_copy_at: Host::has_copy_at,
        hold: Host::hold_copy,
    };
}

pub(super) struct PinnedHeader {
    pub(super) node: usize,
    pane: usize,
    pub(super) index: Signal<usize>,
    pub(super) shows: usize,
    pub(super) key: Option<u64>,
    pub(super) scope: Scope,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StickyRange {
    pub(super) list: usize,
    top: f64,
    room: f64,
}

fn pinned_copy(header: Element) -> Element {
    let mut copy = column().child(header).offset([0.0, 0.0]);
    copy.floats = true;
    copy
}

// Each by itself, as one that waits may be far from the one at the top.
fn move_copies_by_key(pane: usize, count: usize, keys: &Keys, update: &mut KeyUpdate) {
    let (before, copied) = read(|host| {
        let rows = host.panes[pane].rows.as_ref();
        let copies = rows.into_iter().flat_map(|rows| &rows.pinned);
        let copies = copies.map(|copy| (copy.key, copy.shows));
        let before = rows.map_or(0, |rows| rows.heights.count());
        (before, copies.collect::<Vec<_>>())
    });
    let copied = copied.chunks(1);
    let found = copied.flat_map(|copy| find_keys(copy, [before, count], &**keys));
    let found = found.collect::<Vec<_>>();
    with(|host| host.move_copies(pane, &found, update));
}

impl Rows {
    fn take_pinned_past(&mut self, count: usize) -> Vec<(usize, Scope)> {
        let past = |pin: &mut PinnedHeader| pin.shows >= count;
        let past = self.pinned.extract_if(.., past);
        past.map(|pin| (pin.node, pin.scope)).collect()
    }
}

impl Host {
    pub(super) fn hold_back(&mut self, copy: usize, scale: f32, at_rest: bool) {
        if let Some(stick) = self.panes[copy].stick
            && let Some(rows) = &self.panes[stick.list].rows
            && let Some(sticky) = rows.sticky
        {
            (sticky.hold)(self, copy, stick, (scale, at_rest));
        }
    }

    fn hold_copy(&mut self, copy: usize, stick: StickyRange, (scale, at_rest): (f32, bool)) {
        let list = &self.panes[stick.list];
        let (Some(rows), Some(node)) = (&list.rows, list.node) else {
            return;
        };
        let above = f64::from(self.nodes.frames[rows.spacer].y - self.nodes.frames[node].y);
        let pulled = list.overscroll();
        let top = list.way.scrolled + pulled - above + f64::from(list.way.content_insets[0]);
        let stuck = (top - stick.top).clamp(0.0, stick.room);
        let gone = list.way.scrolled - list.way.base + pulled;
        let from = self.panes[list.parent].place.offset[1];

        let pane = &mut self.panes[copy];
        let [_, down] = pane.moved_by(None).map(f64::from);
        pane.place.offset[1] = from + to_edge(down + stuck - gone, scale, at_rest);
        if pane.widen_stride([0.0, (down + stuck) as f32]) {
            self.forget_spreads_around(copy);
        }
    }

    fn has_copy_at(&self, pane: usize, scrolled: f64) -> bool {
        let way = &self.panes[pane].way;
        let (Some(rows), Some([above, _])) =
            (&self.panes[pane].rows, self.start_and_room_of_rows(pane))
        else {
            return true;
        };
        let top = scrolled - above + f64::from(way.content_insets[0]);
        let first = rows.heights.visible(top, top, rows.gap).0;
        let heads = rows.heights.headers();
        let before = heads.partition_point(|head| *head <= first);
        let head = before.checked_sub(1).map(|at| heads[at]);
        head.is_none_or(|head| rows.pinned.iter().any(|pin| pin.shows == head))
    }

    fn update_pinned(&mut self, pane: usize, tops: [f64; 2], wanted: &mut Vec<DeferredWork>) {
        let owner = self.panes[pane].owner;
        let (base, scale) = (self.panes[pane].way.base, self.view.2);
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        let topmost = |top: f64| rows.heights.visible(top, top, rows.gap).0;
        let [first, last] = tops.map(topmost);
        let heads = rows.heights.headers();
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
            let reused = if rows.keep_items { None } else { free.pop() };
            match reused {
                Some(slot) => {
                    let pin = &mut rows.pinned[slot];
                    (pin.shows, pin.key) = (*head, None);
                    if rows.keys.is_some() {
                        self.lists.without_key.push((pane, pin.node, *head));
                    }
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
                    sticky: rows.sticky,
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
        let is_measured = rows.heights.is_measured();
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
            let header = self.nodes.tree.first_child(node).into_iter();
            for part in header.chain([node]).filter(|_| !is_measured) {
                self.set_length_along(part, Axis::Vertical, height);
            }
            self.lift_copy(node, [0.0, lift]);
        }
    }

    fn move_copies(&mut self, pane: usize, found: &[Option<usize>], update: &mut KeyUpdate) {
        let Some(rows) = &mut self.panes.all[pane].rows else {
            return;
        };
        for (mut copy, found) in std::mem::take(&mut rows.pinned).into_iter().zip(found) {
            if *found != Some(copy.shows) {
                rows.pinned_for = None;
            }
            let Some(index) = *found else {
                self.lists.scratch.unpinned.push(copy.node);
                update.ended_scopes.push((copy.scope, None));
                continue;
            };
            if copy.shows != index {
                update.moved.push((copy.index, index));
                copy.shows = index;
            }
            rows.pinned.push(copy);
        }
    }

    // Of those whose row is out of sight, as it tells of itself otherwise.
    fn tell_ends_of_copies(&self, index: usize, lines: &mut Vec<(usize, f32)>) {
        let (axis, rows) = (self.panes[index].way.axis, self.panes[index].rows.iter());
        let ends = rows.flat_map(|rows| {
            let has_row = |shows| rows.mounted.iter().any(|row| row.shown_index == shows);
            let alone = rows.pinned.iter().filter(move |copy| !has_row(copy.shows));
            alone.filter_map(move |copy| {
                let end = self.nodes.end_along(copy.node, axis)?;
                Some((rows.heights.line_of(copy.shows), end))
            })
        });
        lines.extend(ends);
    }

    fn lift_copy(&mut self, node: usize, lift: [f32; 2]) {
        if self.nodes.lifts[node] != lift {
            self.nodes.lifts[node] = lift;
            self.touch(node);
            self.pending.lifted = true;
        }
    }

    fn add_pinned(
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
        let (spacer, is_measured) = (rows.spacer, rows.heights.is_measured());
        self.restyle_draft(node, |style| make_absolute(style, Axis::Vertical));
        let header = self.nodes.tree.first_child(node).into_iter();
        for part in header.chain([node]).filter(|_| !is_measured) {
            self.restyle_draft(part, |style| give_length(style, Axis::Vertical, height));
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
                key: None,
                scope,
            });
            rows.pinned_for = None;
            if rows.keys.is_some() {
                self.lists.without_key.push((pane, node, shows));
            }
        }
        self.pending.layout = true;
        self.touch(node);
        bindings
    }
}
