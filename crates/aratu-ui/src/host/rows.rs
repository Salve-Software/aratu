//! The rows of a list, mounted near its box and given to other places as it scrolls.

use std::rc::Rc;

use aratu_layout::{Length, Side, Style};
use aratu_reactive::{Scope, Signal};
use aratu_scene::Scene;

use super::bindings::Binding;
use super::keys::{Changed, Was};
use super::pinned::Pinned;
use super::regions::{Wanted, mount_wanted};
use super::{Host, glide, with};
use crate::element::lists::{Keys, RowSpec};
use crate::element::{Element, column};
use crate::heights::Heights;

/// Rows a list keeps mounted beyond the ones in its box, at each end.
const OVERSCAN: usize = 2;

/// How far a list scrolls before its rows get a nearer origin: `f32` is exact enough to here.
const REBASE: f64 = 65_536.0;

/// The rows of a list, mounted near its box; each shows whichever index its signal holds.
pub(super) struct Rows {
    pub(super) heights: Heights,
    pub(super) keys: Option<Keys>,
    pub(super) changed: Option<Changed>,
    pub(super) settled: bool,
    pub(super) gap: f32,
    pub(super) measured_width: Option<f32>,
    pub(super) trim: bool,
    pub(super) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(super) spacer: usize,
    pub(super) mounted: Vec<Row>,
    pub(super) window: (usize, usize),
    pub(super) heads: Option<Rc<[usize]>>,
    pub(super) pinned: Vec<Pinned>,
    pub(super) pinned_for: Option<(usize, usize, f64)>,
}

pub(super) struct Row {
    height: Option<f32>,
    pub(super) scope: Scope,
    pub(super) node: usize,
    pub(super) index: Signal<usize>,
    pub(super) shows: usize,
    pub(super) key: Option<u64>,
    pub(super) was: Option<Was>,
}

#[derive(Default)]
pub(super) struct RowScratch {
    covered: Vec<bool>,
    free: Vec<usize>,
    placements: Vec<(usize, f32, Option<f32>)>,
    pub(super) wanted: Vec<Wanted>,
    pub(super) unpinned: Vec<usize>,
}

/// What is to be done to the rows of the lists.
#[derive(Default)]
pub(super) struct Lists {
    pub(super) scratch: RowScratch,
    pub(super) rekeyed: Vec<usize>,
    pub(super) unnamed: Vec<(usize, usize, usize)>,
    pub(super) renewed: Vec<usize>,
}

impl Host {
    /// Has a scroll element show the rows of a list, which are mounted as they come near its box.
    pub(super) fn add_rows(
        &mut self,
        scene: &mut Scene,
        (pane, node): (usize, usize),
        spec: RowSpec,
        gap: f32,
        bindings: &mut Vec<Binding>,
    ) {
        let (heights, read) = spec.heights.split(Heights::Variable(Vec::new()));
        if read.is_some() || spec.keys.is_some() {
            bindings.push(Binding::Rows(pane, read, spec.keys.clone()));
        }
        if matches!(heights, Heights::Measured(_)) {
            self.panes.measured.push(pane);
        }
        let spacer = column().height(heights.extent(gap) as f32);
        let spacer = self.add(scene, pane, spacer, Some(node), bindings);
        self.panes[pane].rows = Some(Box::new(Rows {
            heights,
            keys: spec.keys,
            changed: None,
            settled: false,
            gap,
            measured_width: None,
            trim: false,
            build: spec.build,
            spacer,
            mounted: Vec::new(),
            window: (0, 0),
            heads: spec.heads.filter(|_| spec.sticky),
            pinned: Vec::new(),
            pinned_for: None,
        }));
    }

    /// Mounts one more row of a list, showing `shows`.
    pub(super) fn add_row(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        mut row: Element,
        index: Signal<usize>,
        shows: usize,
        scope: Scope,
    ) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(rows) = &self.panes[pane].rows else {
            return bindings;
        };
        let spacer = rows.spacer;
        let lift = (rows.heights.offset(shows, rows.gap) - self.panes[pane].base) as f32;
        hang(&mut row.layout);
        let height = if matches!(rows.heights, Heights::Measured(_)) {
            if matches!(row.layout.length(Side::Height), Length::Fraction(_)) {
                row.layout.set(Side::Height, Length::Auto);
            }
            None
        } else {
            let height = rows.heights.height(shows);
            row.layout.set(Side::Height, Length::Points(height));
            Some(height)
        };

        self.panes.mounting = Some(scope);
        let node = self.add(scene, pane, row, Some(spacer), &mut bindings);
        self.panes.mounting = None;
        self.nodes.lifts[node] = lift;
        self.due.layout = true;
        self.touch(node);
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.mounted.push(Row {
                height,
                node,
                index,
                shows,
                scope,
                key: None,
                was: None,
            });
            if rows.keys.is_some() {
                self.lists.unnamed.push((pane, node, shows));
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
            self.due.regions = true;
        }
        self.resize_spacer(pane);
    }

    pub(super) fn resize_spacer(&mut self, pane: usize) {
        let pane = &mut self.panes[pane];
        let Some(rows) = &mut pane.rows else {
            return;
        };
        pane.stale = true;
        self.due.scroll = true;
        rows.window = (0, 0);
        rows.pinned_for = None;
        let spacer = rows.spacer;
        let height = rows.heights.extent(rows.gap) as f32;
        self.set_layout_height(spacer, height);
    }

    pub(super) fn trim_rows(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        rows.trim = false;
        let mut removed = Vec::new();
        rows.mounted.retain(|row| {
            if row.shows < rows.heights.count() {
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
            self.remove(scene, node);
            wanted.push(Wanted::Leave(scope));
        }
    }

    /// Finds the rows that lists have to show, and gives them the ones that went out of sight.
    fn settle_rows(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            let Some(node) = self.panes[index].node else {
                continue;
            };
            let frame = self.nodes.frames[node];
            let (least, most) = self.reach_of(index, glide::REACH);
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            rows.settled = true;
            if frame.h <= 0.0 || rows.heights.count() == 0 {
                continue;
            }
            let above = f64::from(self.nodes.frames[rows.spacer].y - frame.y);
            let (top, bottom) = (least - above, most - above + f64::from(frame.h));
            let (start, end) = rows.heights.visible(top, bottom, rows.gap);
            let at_top = |y: f64| rows.heights.visible(y, y, rows.gap).0;
            let topmost = (at_top(top), at_top(most - above));
            let last = end.saturating_add(OVERSCAN).min(rows.heights.count());
            let first = start.saturating_sub(OVERSCAN).min(last);
            let rebase = (pane.scrolled - pane.base).abs() > REBASE;
            let settled = (first, last) == rows.window && !rebase;
            rows.window = (first, last);
            if rebase {
                pane.base = rows.heights.offset(first, rows.gap);
                self.due.scroll = true;
            }
            self.settle_pins(index, topmost, wanted);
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
                match inside(row.shows) {
                    true => scratch.covered[row.shows - first] = true,
                    false => scratch.free.push(slot),
                }
            }
            let measured = matches!(rows.heights, Heights::Measured(_));
            for shows in (first..last).filter(|shows| !scratch.covered[shows - first]) {
                match scratch.free.pop() {
                    Some(slot) => {
                        let row = &mut rows.mounted[slot];
                        (row.shows, row.key, row.was) = (shows, None, None);
                        self.lists.renewed.push(row.node);
                        if rows.keys.is_some() {
                            self.lists.unnamed.push((index, row.node, shows));
                        }
                        wanted.push(Wanted::Index(row.index, shows));
                        self.due.layout |= measured;
                    }
                    None => wanted.push(Wanted::Row {
                        pane: index,
                        index: shows,
                        build: Rc::clone(&rows.build),
                        owner: pane.owner,
                        pinned: false,
                    }),
                }
            }
            for row in &mut rows.mounted {
                let lift = (rows.heights.offset(row.shows, rows.gap) - pane.base) as f32;
                let resize = row.height.and_then(|before| {
                    let height = rows.heights.height(row.shows);
                    row.height = Some(height);
                    (height != before).then_some(height)
                });
                if self.nodes.lifts[row.node] != lift || resize.is_some() {
                    scratch.placements.push((row.node, lift, resize));
                }
            }
        }
        let mut placements = std::mem::take(&mut self.lists.scratch.placements);
        for (node, lift, resize) in placements.drain(..) {
            if let Some(height) = resize {
                self.set_layout_height(node, height);
            }
            if self.nodes.lifts[node] != lift {
                self.nodes.lifts[node] = lift;
                self.touch(node);
                self.due.lifted = true;
            }
        }
        self.lists.scratch.placements = placements;
        let mut unpinned = std::mem::take(&mut self.lists.scratch.unpinned);
        for node in unpinned.drain(..) {
            self.remove(scene, node);
        }
        self.lists.scratch.unpinned = unpinned;
    }
}

/// Hangs a node from the top of its parent, as wide as it is and out of its flow.
pub(super) fn hang(layout: &mut Style) {
    layout.absolute = true;
    for side in [Side::Left, Side::Top, Side::Right] {
        layout.set(side, Length::Points(0.0));
    }
    layout.set(Side::Bottom, Length::Auto);
}

/// Gives the lists the rows their boxes show now; `true` when something is still to be placed.
pub(super) fn recycle(scene: &mut Scene) -> bool {
    let changed = mount_wanted(scene, |host, scene, wanted| host.settle_rows(scene, wanted));
    let unsettled = |host: &mut Host| host.due.lifted || host.due.layout || host.due.regions;
    changed || with(unsettled)
}
