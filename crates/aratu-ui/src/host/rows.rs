//! Virtualized rows, mounted near the visible area and recycled as the list scrolls.

use std::ops::Range;
use std::rc::Rc;

use aratu_layout::{Axis, Length, Side, Style};
use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;

use super::another_item::Renewed;
use super::bindings::{Binding, RowSources};
use super::cells::Grid;
use super::dynamic::{DeferredWork, run_deferred};
use super::keyed_rows::{ListChange, RowOrigin};
use super::pinned::{PinnedHeader, Sticky};
use super::row_anchor::RowAnchor;
use super::row_kinds::KnownKinds;
use super::way::BOTH_AXES;
use super::{Host, glide};
use crate::element::lists::{Anchor, Keys, RowSpec};
use crate::element::props::Prop;
use crate::element::{Element, column};
use crate::heights::Heights;
use crate::heights::cells::{Share, Span};

const OVERSCAN_ROWS: usize = 2;

// Beyond this offset `f32` is not precise enough for the position of a row.
const MAX_LOCAL_OFFSET: f64 = 65_536.0;

pub(super) struct Rows {
    pub(super) heights: Heights,
    pub(super) keys: Option<Keys>,
    pub(super) kinds: Option<Keys>,
    pub(super) known_kinds: KnownKinds,
    pub(super) keep_items: bool,
    pub(super) changed: Option<ListChange>,
    pub(super) settled: bool,
    pub(super) gap: f32,
    pub(super) gap_across: f32,
    pub(super) grid: Option<&'static Grid>,
    pub(super) share: Option<Share>,
    pub(super) measured_across: Option<f32>,
    pub(super) widened_for: Option<f32>,
    pub(super) trim: bool,
    pub(super) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(super) spacer: usize,
    pub(super) mounted: Vec<Row>,
    pub(super) window: (usize, usize),
    pub(super) anchor: RowAnchor,
    pub(super) sticky: Option<&'static Sticky>,
    pub(super) pinned: Vec<PinnedHeader>,
    pub(super) pinned_for: Option<(usize, usize, f64)>,
    pub(super) held: Option<Signal<usize>>,
}

pub(super) struct Row {
    height: Option<f32>,
    breadth: Option<f32>,
    pub(super) scope: Scope,
    pub(super) node: usize,
    pub(super) index_signal: Signal<usize>,
    pub(super) shown_index: usize,
    pub(super) key: Option<u64>,
    kind: Option<u64>,
    pub(super) origin: Option<RowOrigin>,
}

pub(super) struct RowsNearSight {
    pub(super) first: usize,
    pub(super) last: usize,
    tops: [f64; 2],
}

struct RowPlacement {
    node: usize,
    lift: [f32; 2],
    size: [Option<f32>; 2],
}

#[derive(Default)]
pub(super) struct RowScratch {
    covered: Vec<bool>,
    free: Vec<usize>,
    placements: Vec<RowPlacement>,
    pub(super) deferred: Vec<DeferredWork>,
    pub(super) unpinned: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Lists {
    pub(super) scratch: RowScratch,
    pub(super) rekeyed: Vec<usize>,
    pub(super) without_key: Vec<(usize, usize, usize)>,
    pub(super) anchored: Vec<usize>,
    pub(super) searching: Vec<usize>,
    pub(super) renewed: Vec<Renewed>,
    pub(super) is_scrolled_to: bool,
}

fn gaps_of(style: &Style, axis: Axis) -> [f32; 2] {
    [axis, axis.other()].map(|axis| style.gaps()[axis as usize].max(0.0))
}

impl Rows {
    pub(super) fn in_order(&self) -> Vec<(usize, usize)> {
        let pinned = self.pinned.iter().map(|pin| (pin.shows, pin.node));
        let mounted = self.mounted.iter().map(|row| (row.shown_index, row.node));
        let mut in_order: Vec<(usize, usize)> = Vec::new();
        for (index, node) in pinned.chain(mounted) {
            if let Err(place) = in_order.binary_search_by_key(&index, |(index, _)| *index) {
                in_order.insert(place, (index, node));
            }
        }
        in_order
    }

    pub(super) fn take_gaps(&mut self, style: &Style) -> bool {
        let [gap, across] = gaps_of(style, style.direction);
        let across_before = std::mem::replace(&mut self.gap_across, across);
        let has_other_columns = self.share.is_some() && across_before != across;
        if has_other_columns {
            self.share = None;
        }
        std::mem::replace(&mut self.gap, gap) != gap || has_other_columns
    }

    fn find_free(&self, near: Range<usize>, scratch: &mut RowScratch) {
        scratch.covered.clear();
        scratch.covered.resize(near.len(), false);
        scratch.free.clear();
        for (slot, row) in self.mounted.iter().enumerate() {
            let shows = row.shown_index;
            if near.contains(&shows) && row.kind == self.kind_of(shows) {
                scratch.covered[shows - near.start] = true;
            } else if self.held != Some(row.index_signal) {
                scratch.free.push(slot);
            }
        }
    }

    // One that is as wide comes first, as another needs a layout.
    fn free_for(&self, shows: usize, free: &[usize]) -> Option<usize> {
        let kind = self.kind_of(shows);
        let is_alike = |slot: &usize| self.mounted[*slot].kind == kind;
        let as_wide = self.share.and_then(|share| {
            let breadth = Some(share.breadth_of(self.heights.span_of(shows)));
            let is_as_wide = |slot: &usize| self.mounted[*slot].breadth == breadth;
            free.iter()
                .rposition(|slot| is_as_wide(slot) && is_alike(slot))
        });
        as_wide.or_else(|| free.iter().rposition(is_alike))
    }

    fn place(
        &mut self,
        slot: usize,
        (axis, base, scale): (Axis, f64, f32),
        lifts: &[[f32; 2]],
    ) -> Option<RowPlacement> {
        let (heights, row) = (&self.heights, &mut self.mounted[slot]);
        let (lift, height) = heights.place(row.shown_index, self.gap, base, scale);
        let height = row.height.and_then(|before| {
            row.height = Some(height);
            (height != before).then_some(height)
        });
        let cell = (self.share).map(|share| (share, heights.span_of(row.shown_index)));
        let breadth = cell.and_then(|(share, span)| {
            let breadth = Some(share.breadth_of(span));
            let before = std::mem::replace(&mut row.breadth, breadth);
            breadth.filter(|_| before != breadth)
        });
        let (node, size) = (row.node, on_both_sides(axis, height, breadth));
        let lift = lifted(axis, lift, cell);
        let is_new = lifts[node] != lift || size != [None; 2];
        is_new.then_some(RowPlacement { node, lift, size })
    }

    fn take_out(&mut self, slots: &mut Vec<usize>) -> impl Iterator<Item = (usize, Scope)> {
        let from_the_last = slots.drain(..).rev();
        from_the_last.map(|slot| {
            let row = self.mounted.swap_remove(slot);
            (row.node, row.scope)
        })
    }

    // Those that show a row that is of another kind by now, and that no other row took.
    fn take_strays(&mut self, near: Range<usize>) -> Vec<(usize, Scope)> {
        if self.kinds.is_none() {
            return Vec::new();
        }
        let known = &self.known_kinds;
        let is_stray = |row: &mut Row| {
            near.contains(&row.shown_index) && row.kind != known.of(row.shown_index)
        };
        let strays = self.mounted.extract_if(.., is_stray);
        strays.map(|row| (row.node, row.scope)).collect()
    }
}

impl Host {
    pub(super) fn add_rows(
        &mut self,
        scene: &mut Scene,
        (pane, node): (usize, usize),
        spec: RowSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let axis = self.panes[pane].way.axis;
        assert!(
            axis == Axis::Vertical || spec.sticky.is_none(),
            "the headers of a list that is horizontal are not sticky"
        );
        if let Some(list) = spec.reordered {
            assert!(
                spec.keys.is_some(),
                "a list that is reorderable needs `keys`"
            );
            list.set(self.node_ref(node));
        }
        let [gap, gap_across] = gaps_of(&self.nodes.tree.style(node), axis);
        let (heights, read) = spec.heights.split(Heights::default());
        bindings.extend(binding_of_rows(pane, read, [&spec.keys, &spec.kinds]));
        let depends_on_layout = heights.is_measured() || heights.is_grid();
        if depends_on_layout || self.panes[pane].across.is_some() {
            self.panes.measured.push(pane);
        }
        let extent = heights.extent(gap) as f32;
        let mut spacer = match axis {
            Axis::Horizontal => column().width(extent),
            Axis::Vertical => column().height(extent),
        };
        let spacer = self.add_draft(&mut spacer, None);
        self.attach(scene, pane, spacer, Some(node), bindings);
        self.panes[pane].rows = Some(Box::new(Rows {
            heights,
            keys: spec.keys,
            kinds: spec.kinds,
            known_kinds: KnownKinds::default(),
            keep_items: spec.keep_items,
            changed: None,
            settled: false,
            gap,
            gap_across,
            grid: spec.grid,
            share: None,
            measured_across: None,
            widened_for: None,
            trim: false,
            build: spec.build,
            spacer,
            mounted: Vec::new(),
            window: (0, 0),
            anchor: RowAnchor::default(),
            sticky: spec.sticky,
            pinned: Vec::new(),
            pinned_for: None,
            held: None,
        }));
        self.bind_anchor(pane, spec.anchor, bindings);
    }

    fn bind_anchor(
        &mut self,
        pane: usize,
        anchor: Prop<Option<Anchor>>,
        bindings: &mut Vec<Binding>,
    ) {
        match anchor {
            Prop::Fixed(anchor) => self.ask_anchor(pane, anchor),
            Prop::Reactive(read) => bindings.push(Binding::Anchor(pane, read)),
        }
    }

    // Those that are mounted stay, and the new description says how others are built.
    pub(super) fn renew_rows(&mut self, pane: usize, spec: RowSpec, bindings: &mut Vec<Binding>) {
        if let Some((list, node)) = spec.reordered.zip(self.panes[pane].node) {
            list.set(self.node_ref(node));
        }
        let (heights, read) = spec.heights.split(Heights::default());
        let has_fixed_heights = read.is_none();
        bindings.extend(binding_of_rows(pane, read, [&spec.keys, &spec.kinds]));
        self.bind_anchor(pane, spec.anchor, bindings);
        if let Some(rows) = &mut self.panes[pane].rows {
            (rows.keys, rows.kinds, rows.build) = (spec.keys, spec.kinds, spec.build);
            rows.keep_items = spec.keep_items;
            (rows.grid, rows.sticky) = (spec.grid, spec.sticky);
            rows.pinned_for = None;
        }
        if has_fixed_heights {
            self.set_heights(pane, heights);
        }
    }

    pub(super) fn add_row(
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
        let spacer = rows.spacer;
        let axis = self.panes[pane].way.axis;
        let (base, scale) = (self.panes[pane].way.base, self.view.2);
        let (lift, height) = rows.heights.place(shows, rows.gap, base, scale);
        let is_measured = rows.heights.is_measured();
        let height = (!is_measured).then_some(height);
        let cell = rows.share.map(|share| (share, rows.heights.span_of(shows)));
        let breadth = cell.map(|(share, span)| share.breadth_of(span));
        let goes_both_ways = self.panes[pane].across.is_some();
        self.restyle_draft(node, |style| {
            make_absolute(style, axis);
            style.max_content = match axis {
                Axis::Horizontal => is_measured,
                Axis::Vertical => goes_both_ways,
            };
            if goes_both_ways {
                let (end, least) = sides_across(axis);
                style.set(end, Length::Auto);
                style.set(least, Length::Fraction(1.0));
            }
            if let Some(breadth) = breadth {
                style.set(sides_across(axis).0, Length::Auto);
                give_length(style, axis.other(), breadth);
            }
            match (height, style.length(length_along(axis))) {
                (Some(height), _) => give_length(style, axis, height),
                (None, Length::Fraction(_)) => style.set(length_along(axis), Length::Auto),
                (None, _) => {}
            }
        });

        self.panes.mounting = Some(scope);
        let bindings = self.mount_draft(scene, pane, node, Some(spacer));
        self.panes.mounting = None;
        self.nodes.lifts[node] = lifted(axis, lift, cell);
        self.pending.layout = true;
        self.touch(node);
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.mounted.push(Row {
                height,
                breadth,
                node,
                index_signal: index,
                shown_index: shows,
                scope,
                key: None,
                kind: rows.kind_of(shows),
                origin: None,
            });
            if rows.keys.is_some() {
                self.lists.without_key.push((pane, node, shows));
            }
        }
        bindings
    }

    pub(super) fn set_heights(&mut self, pane: usize, heights: Heights) {
        let Some(rows) = &mut self.panes.all[pane].rows else {
            return;
        };
        let count = heights.count();
        let old_count = rows.heights.count();
        if heights == rows.heights {
            return;
        }
        if count < old_count {
            rows.trim = true;
            self.pending.regions = true;
        }
        if rows.heights.goes_on_as(&heights) {
            if rows.heights.is_of_as_many_as(&heights) {
                return;
            }
            rows.heights.go_on_as(&heights);
        } else {
            let depends_on_layout = heights.is_measured() || heights.is_grid();
            if depends_on_layout && !self.panes.measured.contains(&pane) {
                self.panes.measured.push(pane);
            }
            rows.heights = heights;
            if let Some((share, grid)) = rows.share.take().zip(rows.grid) {
                (grid.fit)(self, pane, share.breadth);
            }
        }
        self.resize_spacer(pane);
    }

    pub(super) fn resize_spacer(&mut self, index: usize) {
        let pane = &mut self.panes[index];
        let Some(rows) = &mut pane.rows else {
            return;
        };
        pane.needs_travel = true;
        pane.way.end_of_content = None;
        rows.window = (0, 0);
        rows.pinned_for = None;
        let (spacer, axis) = (rows.spacer, pane.way.axis);
        let extent = rows.heights.extent(rows.gap) as f32;
        self.place_again(index);
        self.set_length_along(spacer, axis, extent);
    }

    pub(super) fn place_rows_again(&mut self) {
        for pane in &mut self.panes.all {
            if let Some(rows) = &mut pane.rows {
                rows.window = (0, 0);
                rows.pinned_for = None;
                rows.widened_for = None;
            }
        }
    }

    pub(super) fn trim_rows(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        wanted: &mut Vec<DeferredWork>,
    ) {
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        rows.trim = false;
        let mut removed = match rows.sticky {
            Some(sticky) => (sticky.take_past)(rows, rows.heights.count()),
            None => Vec::new(),
        };
        rows.mounted.retain(|row| {
            if row.shown_index < rows.heights.count() {
                return true;
            }
            removed.push((row.node, row.scope));
            false
        });
        if removed.is_empty() {
            return;
        }
        rows.window = (0, 0);
        for (node, scope) in removed {
            self.remove_around_held(scene, node);
            wanted.push(DeferredWork::Dispose(scope));
        }
    }

    pub(super) fn rows_near_sight(&self, index: usize) -> Option<RowsNearSight> {
        let pane = &self.panes[index];
        let rows = pane.rows.as_ref()?;
        let [above, room] = self.start_and_room_of_rows(index)?;
        if room <= 0.0 || rows.heights.count() == 0 {
            return None;
        }
        let (least, most) = self.scroll_range(index, &pane.way, glide::MOUNT_WINDOW);
        let bar = f64::from(pane.way.content_insets[0]);
        let Range { start, end } = self.rows_within(index, 0.0)?;
        let overscan = OVERSCAN_ROWS * rows.heights.columns();
        let last = (end.saturating_add(overscan)).min(rows.heights.count());
        Some(RowsNearSight {
            first: start.saturating_sub(overscan).min(last),
            last,
            tops: [least - above, most - above + bar],
        })
    }

    pub(super) fn rows_within(&self, index: usize, distance: f64) -> Option<Range<usize>> {
        let pane = &self.panes[index];
        let rows = pane.rows.as_ref()?;
        let [above, room] = self.start_and_room_of_rows(index)?;
        let (least, most) = self.scroll_range(index, &pane.way, glide::MOUNT_WINDOW);
        let (top, bottom) = (least - above, most - above + room);
        let (start, end) = (rows.heights).visible(top - distance, bottom + distance, rows.gap);
        Some(start..end)
    }

    #[inline]
    pub(super) fn start_and_room_of_rows(&self, index: usize) -> Option<[f64; 2]> {
        let pane = &self.panes[index];
        let node = pane.node?;
        let frames = [node, pane.rows.as_ref()?.spacer].map(|node| self.nodes.frames[node]);
        let [view, rows] = frames;
        let [before, room] = match pane.way.axis {
            Axis::Vertical => [rows.y - view.y, view.h],
            Axis::Horizontal if self.is_mirrored(node) => {
                [view.x + view.w - rows.x - rows.w, view.w]
            }
            Axis::Horizontal => [rows.x - view.x, view.w],
        };
        Some([f64::from(before), f64::from(room)])
    }

    fn recycle_rows(&mut self, scene: &mut Scene, wanted: &mut Vec<DeferredWork>) {
        let mut strays = Vec::new();
        for at in 0..self.panes.followed.len() {
            let index = self.panes.followed[at];
            if let Some(rows) = &mut self.panes[index].rows {
                rows.settled = true;
            }
            let Some(near) = self.rows_near_sight(index) else {
                continue;
            };
            let Range {
                start: first,
                end: last,
            } = self.rows_ahead(index, near.first..near.last);
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            let rebase = (pane.way.scrolled - pane.way.base).abs() > MAX_LOCAL_OFFSET;
            let before = std::mem::replace(&mut rows.window, (first, last));
            let settled = (first, last) == before && !rebase;
            let sticky = rows.sticky;
            if rebase {
                pane.way.base = rows.heights.offset(first, rows.gap);
                self.place_again(index);
            }
            if let Some(sticky) = sticky {
                (sticky.update)(self, index, near.tops, wanted);
            }
            if settled {
                continue;
            }
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };

            let scratch = &mut self.lists.scratch;
            rows.find_free(first..last, scratch);
            if rows.keep_items {
                strays.extend(rows.take_out(&mut scratch.free));
            }
            let origin = (pane.way.axis, pane.way.base, self.view.2);
            let have_all_moved = before == (0, 0) || rebase;
            let measured = rows.heights.is_measured();
            let comes_with_the_list = rows.mounted.is_empty();
            for shows in (first..last).filter(|shows| !scratch.covered[shows - first]) {
                let is_any_free = !scratch.free.is_empty();
                let free = is_any_free.then(|| rows.free_for(shows, &scratch.free));
                match free.flatten().map(|at| scratch.free.swap_remove(at)) {
                    Some(slot) => {
                        let row = &mut rows.mounted[slot];
                        (row.shown_index, row.key, row.origin) = (shows, None, None);
                        self.lists.renewed.push(Renewed {
                            node: row.node,
                            scope: row.scope,
                        });
                        if rows.keys.is_some() {
                            self.lists.without_key.push((index, row.node, shows));
                        }
                        wanted.push(DeferredWork::Index(row.index_signal, shows));
                        self.pending.layout |= measured;
                        if !have_all_moved {
                            let placement = rows.place(slot, origin, &self.nodes.lifts);
                            scratch.placements.extend(placement);
                        }
                    }
                    None => wanted.push(DeferredWork::Row {
                        pane: index,
                        index: shows,
                        build: Rc::clone(&rows.build),
                        owner: pane.owner,
                        sticky: None,
                        comes_with_the_list,
                    }),
                }
            }
            strays.extend(rows.take_strays(first..last));
            let moved = 0..if have_all_moved {
                rows.mounted.len()
            } else {
                0
            };
            for slot in moved {
                (scratch.placements).extend(rows.place(slot, origin, &self.nodes.lifts));
            }
        }
        self.place_moved_rows();
        let mut unpinned = std::mem::take(&mut self.lists.scratch.unpinned);
        for node in unpinned.drain(..) {
            self.remove_around_held(scene, node);
        }
        self.lists.scratch.unpinned = unpinned;
        let mut ended = Vec::with_capacity(strays.len());
        for (node, scope) in strays {
            self.remove_around_held(scene, node);
            ended.push(DeferredWork::Dispose(scope));
        }
        wanted.splice(0..0, ended);
    }

    fn place_moved_rows(&mut self) {
        let mut placements = std::mem::take(&mut self.lists.scratch.placements);
        for placement in placements.drain(..) {
            let RowPlacement { node, lift, size } = placement;
            for (axis, length) in BOTH_AXES.into_iter().zip(size) {
                if let Some(length) = length {
                    self.set_length_along(node, axis, length);
                }
            }
            if self.nodes.lifts[node] != lift {
                self.nodes.lifts[node] = lift;
                self.touch(node);
                self.pending.lifted = true;
            }
        }
        self.lists.scratch.placements = placements;
    }
}

fn binding_of_rows(
    pane: usize,
    heights: Option<Box<dyn Fn() -> Heights>>,
    [keys, kinds]: [&Option<Keys>; 2],
) -> Option<Binding> {
    let is_read = heights.is_some() || keys.is_some() || kinds.is_some();
    is_read.then(|| {
        let sources = RowSources {
            heights,
            keys: keys.clone(),
            kinds: kinds.clone(),
        };
        Binding::Rows(pane, sources)
    })
}

fn lifted(axis: Axis, along: f32, cell: Option<(Share, Span)>) -> [f32; 2] {
    let across = cell.map_or(0.0, |(share, span)| share.start_of(span));
    on_both_sides(axis, along, across)
}

fn on_both_sides<T>(axis: Axis, along: T, across: T) -> [T; 2] {
    match axis {
        Axis::Horizontal => [along, across],
        Axis::Vertical => [across, along],
    }
}

pub(super) fn make_absolute(layout: &mut Style, axis: Axis) {
    layout.absolute = true;
    let [(across, _), (end, _)] = [axis, axis.other()].map(sides_across);
    for side in [Side::Left, Side::Top, across] {
        layout.set(side, Length::Points(0.0));
    }
    layout.set(end, Length::Auto);
}

// The end of a row across the list, and the least that it takes there.
pub(super) fn sides_across(axis: Axis) -> (Side, Side) {
    match axis {
        Axis::Horizontal => (Side::Bottom, Side::MinHeight),
        Axis::Vertical => (Side::Right, Side::MinWidth),
    }
}

fn length_along(axis: Axis) -> Side {
    match axis {
        Axis::Horizontal => Side::Width,
        Axis::Vertical => Side::Height,
    }
}

// What its margins leave of it, so that a row keeps to its place.
pub(super) fn give_length(layout: &mut Style, axis: Axis, length: f32) {
    let margins = match axis {
        Axis::Horizontal => [Side::MarginLeft, Side::MarginRight],
        Axis::Vertical => [Side::MarginTop, Side::MarginBottom],
    };
    let [before, after] = margins.map(|side| match layout.length(side) {
        Length::Points(points) => points,
        _ => 0.0,
    });
    let length = length - before - after;
    layout.set(length_along(axis), Length::Points(length));
}

pub(super) fn recycle(scene: &mut Scene) -> bool {
    let mut is_unsettled = false;
    let changed = run_deferred(scene, |host, scene, wanted| {
        host.recycle_rows(scene, wanted);
        let pending = &host.pending;
        is_unsettled = pending.lifted || pending.layout || pending.regions;
    });
    changed || is_unsettled
}
