//! Virtualized rows, mounted near the visible area and recycled as the list scrolls.

use std::ops::Range;
use std::rc::Rc;

use aratu_layout::{Length, Side, Style};
use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;

use super::bindings::{Binding, RowSources};
use super::dynamic::{DeferredWork, run_deferred};
use super::keyed_rows::{ListChange, RowOrigin};
use super::pinned::PinnedHeader;
use super::row_anchor::RowAnchor;
use super::row_kinds::KnownKinds;
use super::{Host, glide, with};
use crate::element::lists::{Anchor, Keys, RowSpec};
use crate::element::props::Prop;
use crate::element::{Element, column};
use crate::heights::Heights;

const OVERSCAN_ROWS: usize = 2;

// Beyond this offset `f32` is not precise enough for the position of a row.
const MAX_LOCAL_OFFSET: f64 = 65_536.0;

pub(super) struct Rows {
    pub(super) heights: Heights,
    pub(super) keys: Option<Keys>,
    pub(super) kinds: Option<Keys>,
    pub(super) known_kinds: KnownKinds,
    pub(super) changed: Option<ListChange>,
    pub(super) settled: bool,
    pub(super) gap: f32,
    pub(super) measured_width: Option<f32>,
    pub(super) trim: bool,
    pub(super) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(super) spacer: usize,
    pub(super) mounted: Vec<Row>,
    pub(super) window: (usize, usize),
    pub(super) anchor: RowAnchor,
    pub(super) headers: Option<Rc<[usize]>>,
    pub(super) pinned: Vec<PinnedHeader>,
    pub(super) pinned_for: Option<(usize, usize, f64)>,
}

pub(super) struct Row {
    height: Option<f32>,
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
    topmost: (usize, usize),
}

#[derive(Default)]
pub(super) struct RowScratch {
    covered: Vec<bool>,
    free: Vec<usize>,
    placements: Vec<(usize, f32, Option<f32>)>,
    pub(super) deferred: Vec<DeferredWork>,
    pub(super) unpinned: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Lists {
    pub(super) scratch: RowScratch,
    pub(super) rekeyed: Vec<usize>,
    pub(super) without_key: Vec<(usize, usize, usize)>,
    pub(super) anchored: Vec<usize>,
    pub(super) renewed: Vec<usize>,
}

impl Rows {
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
        if let Some(list) = spec.reordered {
            assert!(
                spec.keys.is_some(),
                "a list that is reorderable needs `keys`"
            );
            list.set(self.node_ref(node));
        }
        let gap = self.nodes.tree.style(node).gaps[1].max(0.0);
        let (heights, read) = spec.heights.split(Heights::Variable(Vec::new()));
        bindings.extend(binding_of_rows(pane, read, [&spec.keys, &spec.kinds]));
        if matches!(heights, Heights::Measured(_)) {
            self.panes.measured.push(pane);
        }
        let mut spacer = column().height(heights.extent(gap) as f32);
        let spacer = self.add_draft(&mut spacer, None);
        self.attach(scene, pane, spacer, Some(node), bindings);
        self.panes[pane].rows = Some(Box::new(Rows {
            heights,
            keys: spec.keys,
            kinds: spec.kinds,
            known_kinds: KnownKinds::default(),
            changed: None,
            settled: false,
            gap,
            measured_width: None,
            trim: false,
            build: spec.build,
            spacer,
            mounted: Vec::new(),
            window: (0, 0),
            anchor: RowAnchor::default(),
            headers: spec.headers.filter(|_| spec.sticky),
            pinned: Vec::new(),
            pinned_for: None,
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
        let (heights, read) = spec.heights.split(Heights::Variable(Vec::new()));
        let has_fixed_heights = read.is_none();
        bindings.extend(binding_of_rows(pane, read, [&spec.keys, &spec.kinds]));
        self.bind_anchor(pane, spec.anchor, bindings);
        if let Some(rows) = &mut self.panes[pane].rows {
            (rows.keys, rows.kinds, rows.build) = (spec.keys, spec.kinds, spec.build);
            rows.headers = spec.headers.filter(|_| spec.sticky);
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
        let (base, scale) = (self.panes[pane].base, self.view.2);
        let (lift, height) = rows.heights.place(shows, rows.gap, base, scale);
        let is_measured = matches!(rows.heights, Heights::Measured(_));
        let height = (!is_measured).then_some(height);
        self.restyle_draft(node, |style| {
            make_absolute(style);
            match (height, style.length(Side::Height)) {
                (Some(height), _) => give_height(style, height),
                (None, Length::Fraction(_)) => style.set(Side::Height, Length::Auto),
                (None, _) => {}
            }
        });

        self.panes.mounting = Some(scope);
        let bindings = self.mount_draft(scene, pane, node, Some(spacer));
        self.panes.mounting = None;
        self.nodes.lifts[node] = lift;
        self.pending.layout = true;
        self.touch(node);
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.mounted.push(Row {
                height,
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
        if let (Heights::Measured(live), Heights::Measured(_)) = (&mut rows.heights, &heights) {
            if count == old_count {
                return;
            }
            live.resize(count);
        } else {
            if matches!(heights, Heights::Measured(_)) {
                self.panes.measured.push(pane);
            }
            rows.heights = heights;
        }
        if count < old_count {
            rows.trim = true;
            self.pending.regions = true;
        }
        self.resize_spacer(pane);
    }

    pub(super) fn resize_spacer(&mut self, pane: usize) {
        let pane = &mut self.panes[pane];
        let Some(rows) = &mut pane.rows else {
            return;
        };
        pane.needs_travel = true;
        self.pending.scroll = true;
        rows.window = (0, 0);
        rows.pinned_for = None;
        let spacer = rows.spacer;
        let height = rows.heights.extent(rows.gap) as f32;
        self.set_layout_height(spacer, height);
    }

    pub(super) fn place_rows_again(&mut self) {
        for pane in &mut self.panes.all {
            if let Some(rows) = &mut pane.rows {
                rows.window = (0, 0);
                rows.pinned_for = None;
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
        let mut removed = Vec::new();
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
        let (frame, rows) = (self.nodes.frames[pane.node?], pane.rows.as_ref()?);
        if frame.h <= 0.0 || rows.heights.count() == 0 {
            return None;
        }
        let (least, most) = self.scroll_range(index, glide::MOUNT_WINDOW);
        let above = f64::from(self.nodes.frames[rows.spacer].y - frame.y);
        let bar = f64::from(pane.content_insets[0]);
        let at_top = |y: f64| rows.heights.visible(y, y, rows.gap).0;
        let Range { start, end } = self.rows_within(index, 0.0)?;
        let last = (end.saturating_add(OVERSCAN_ROWS)).min(rows.heights.count());
        Some(RowsNearSight {
            first: start.saturating_sub(OVERSCAN_ROWS).min(last),
            last,
            topmost: (at_top(least - above), at_top(most - above + bar)),
        })
    }

    pub(super) fn rows_within(&self, index: usize, distance: f64) -> Option<Range<usize>> {
        let pane = &self.panes[index];
        let (frame, rows) = (self.nodes.frames[pane.node?], pane.rows.as_ref()?);
        let (least, most) = self.scroll_range(index, glide::MOUNT_WINDOW);
        let above = f64::from(self.nodes.frames[rows.spacer].y - frame.y);
        let (top, bottom) = (least - above, most - above + f64::from(frame.h));
        let (start, end) = (rows.heights).visible(top - distance, bottom + distance, rows.gap);
        Some(start..end)
    }

    fn recycle_rows(&mut self, scene: &mut Scene, wanted: &mut Vec<DeferredWork>) {
        let mut strays = Vec::new();
        for at in 0..self.panes.scrollers.len() {
            let index = self.panes.scrollers[at];
            if let Some(rows) = &mut self.panes[index].rows {
                rows.settled = true;
            }
            let Some(near) = self.rows_near_sight(index) else {
                continue;
            };
            let topmost = near.topmost;
            let Range {
                start: first,
                end: last,
            } = self.rows_ahead(index, near.first..near.last);
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            let rebase = (pane.scrolled - pane.base).abs() > MAX_LOCAL_OFFSET;
            let settled = (first, last) == rows.window && !rebase;
            rows.window = (first, last);
            if rebase {
                pane.base = rows.heights.offset(first, rows.gap);
                self.pending.scroll = true;
            }
            self.update_pinned(index, topmost, wanted);
            if settled {
                continue;
            }
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };

            let inside = |shows: usize| (first..last).contains(&shows);
            let scratch = &mut self.lists.scratch;
            scratch.covered.clear();
            scratch.covered.resize(last - first, false);
            scratch.free.clear();
            for (slot, row) in rows.mounted.iter().enumerate() {
                if inside(row.shown_index) && row.kind == rows.kind_of(row.shown_index) {
                    scratch.covered[row.shown_index - first] = true;
                } else {
                    scratch.free.push(slot);
                }
            }
            let measured = matches!(rows.heights, Heights::Measured(_));
            for shows in (first..last).filter(|shows| !scratch.covered[shows - first]) {
                let kind = rows.kind_of(shows);
                let is_alike = |slot: &usize| rows.mounted[*slot].kind == kind;
                let alike = scratch.free.iter().rposition(is_alike);
                match alike.map(|at| scratch.free.swap_remove(at)) {
                    Some(slot) => {
                        let row = &mut rows.mounted[slot];
                        (row.shown_index, row.key, row.origin) = (shows, None, None);
                        self.lists.renewed.push(row.node);
                        if rows.keys.is_some() {
                            self.lists.without_key.push((index, row.node, shows));
                        }
                        wanted.push(DeferredWork::Index(row.index_signal, shows));
                        self.pending.layout |= measured;
                    }
                    None => wanted.push(DeferredWork::Row {
                        pane: index,
                        index: shows,
                        build: Rc::clone(&rows.build),
                        owner: pane.owner,
                        pinned: false,
                    }),
                }
            }
            strays.extend(rows.take_strays(first..last));
            let (heights, gap, scale) = (&rows.heights, rows.gap, self.view.2);
            for row in &mut rows.mounted {
                let (lift, height) = heights.place(row.shown_index, gap, pane.base, scale);
                let resize = row.height.and_then(|before| {
                    row.height = Some(height);
                    (height != before).then_some(height)
                });
                if self.nodes.lifts[row.node] != lift || resize.is_some() {
                    scratch.placements.push((row.node, lift, resize));
                }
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
        for (node, lift, resize) in placements.drain(..) {
            if let Some(height) = resize {
                self.set_layout_height(node, height);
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

pub(super) fn make_absolute(layout: &mut Style) {
    layout.absolute = true;
    for side in [Side::Left, Side::Top, Side::Right] {
        layout.set(side, Length::Points(0.0));
    }
    layout.set(Side::Bottom, Length::Auto);
}

// What its margins leave of it, so that a row keeps to its place.
pub(super) fn give_height(layout: &mut Style, height: f32) {
    let margins = [Side::MarginTop, Side::MarginBottom].map(|side| match layout.length(side) {
        Length::Points(points) => points,
        _ => 0.0,
    });
    let height = height - margins[0] - margins[1];
    layout.set(Side::Height, Length::Points(height));
}

pub(super) fn recycle(scene: &mut Scene) -> bool {
    let changed = run_deferred(scene, |host, scene, wanted| {
        host.recycle_rows(scene, wanted);
    });
    let unsettled =
        |host: &mut Host| host.pending.lifted || host.pending.layout || host.pending.regions;
    changed || with(unsettled)
}
