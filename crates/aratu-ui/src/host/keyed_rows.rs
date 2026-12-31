//! Lists with keys: rows follow their items when the list changes.

use aratu_layout::Axis;
use aratu_reactive::{Effect, Scope, Signal, batch, untrack};
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::dynamic::DeferredWork;
use super::pinned::Sticky;
use super::rows::Row;
use super::{Host, read, with};
use crate::element::lists::Keys;
use crate::heights::Heights;

const KEY_SEARCH_WINDOW: usize = 512;

#[derive(Clone, Copy)]
pub(super) struct RowOrigin {
    index: usize,
    offset: f64,
    across: f32,
}

pub(super) struct ListChange {
    count: usize,
    view: Option<ListView>,
    shifted: f64,
    removed: Vec<Row>,
}

#[derive(Clone, Copy)]
struct ListView {
    scrolled: f64,
    extent: f64,
    above_rows: f64,
}

impl ListView {
    fn top(self) -> f64 {
        self.scrolled.min(self.extent) - self.above_rows
    }
}

#[derive(Clone, Copy)]
struct MatchedRow {
    node: usize,
    index: usize,
    before: usize,
    offset: f64,
}

pub(super) type KnownKey = (Option<u64>, usize);

#[derive(Default)]
pub(super) struct KeyUpdate {
    pub(super) moved: Vec<(Signal<usize>, usize)>,
    pub(super) ended_scopes: Vec<(Scope, Option<Effect>)>,
}

pub(super) fn update_keys(pane: usize, heights: Option<Heights>, keys: &Keys) {
    let mut update = KeyUpdate::default();
    let (count, shown, sticky) = read(|host| host.mounted_keys(pane));
    let (before, count) = (count, heights.as_ref().map_or(count, Heights::count));
    let found = find_keys(&shown, [before, count], &**keys);
    if let Some(sticky) = sticky {
        (sticky.follow_keys)(pane, count, keys, &mut update);
    }
    with(|host| host.move_rows_by_key(pane, heights, &found, &mut update));
    let KeyUpdate {
        moved,
        ended_scopes: ended,
    } = update;
    for (scope, matched) in ended {
        match matched {
            Some(matched) => scope.freeze(&[matched]),
            None => scope.dispose(),
        }
    }
    batch(|| {
        for (signal, index) in moved {
            signal.set(index);
        }
    });
}

pub(super) fn find_keys(
    shown: &[KnownKey],
    [before, count]: [usize; 2],
    key: &dyn Fn(usize) -> u64,
) -> Vec<Option<usize>> {
    let stays = |(known, index): &KnownKey| {
        let stays = *index < count && Some(key(*index)) == *known;
        stays.then_some(*index)
    };
    let mut found: Vec<Option<usize>> = shown.iter().map(stays).collect();
    let Some(last) = shown.iter().map(|(_, index)| *index).max() else {
        if count > 0 {
            key(0);
        }
        return found;
    };
    let missing = shown.iter().zip(&found).enumerate();
    let missing = missing.filter(|(_, (_, found))| found.is_none());
    let mut missing_keys: FxHashMap<u64, usize> = missing
        .filter_map(|(row, ((known, _), _))| Some(((*known)?, row)))
        .collect();
    let first = shown.iter().map(|(_, index)| *index).min().unwrap_or(last);
    let outward = (1..=KEY_SEARCH_WINDOW).flat_map(|by| [Some(last + by), first.checked_sub(by)]);
    let nearby = (first..=last).chain(outward.flatten());
    let nearby = nearby.filter(|index| *index < count);
    match_keys(nearby, key, &mut missing_keys, &mut found);
    let may_be_far = count > before + KEY_SEARCH_WINDOW;
    if may_be_far && found.iter().all(Option::is_none) {
        match_keys(0..count, key, &mut missing_keys, &mut found);
    }
    found
}

fn match_keys(
    indices: impl Iterator<Item = usize>,
    key: &dyn Fn(usize) -> u64,
    missing: &mut FxHashMap<u64, usize>,
    found: &mut [Option<usize>],
) {
    for index in indices {
        if missing.is_empty() {
            return;
        }
        if let Some(row) = missing.remove(&key(index))
            && !found.contains(&Some(index))
        {
            found[row] = Some(index);
        }
    }
}

pub(super) fn refresh_keys() {
    let mut without_key = with(|host| std::mem::take(&mut host.lists.without_key));
    if without_key.is_empty() {
        return;
    }
    for (pane, node, index) in without_key.drain(..) {
        if let Some(keys) = read(|host| host.keys_of(pane)) {
            let key = untrack(|| keys(index));
            with(|host| host.set_row_key(pane, node, key));
        }
    }
    with(|host| host.lists.without_key = without_key);
}

fn longest_increasing(rows: &[MatchedRow]) -> Vec<usize> {
    let mut best: Vec<(usize, Option<usize>)> = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        let before = (0..at).filter(|other| rows[*other].before < row.before);
        let before = before.max_by_key(|other| best[*other].0);
        best.push((before.map_or(1, |other| best[other].0 + 1), before));
    }
    let longest = (0..best.len()).rev().max_by_key(|at| best[*at].0);
    let mut anchors: Vec<usize> = std::iter::successors(longest, |at| best[*at].1).collect();
    anchors.reverse();
    anchors
}

impl Host {
    pub(super) fn keys_of(&self, pane: usize) -> Option<Keys> {
        self.panes[pane].rows.as_ref()?.keys.clone()
    }

    fn set_row_key(&mut self, pane: usize, node: usize, key: u64) {
        let Some(rows) = &mut self.panes[pane].rows else {
            return;
        };
        if let Some(row) = rows.mounted.iter_mut().find(|row| row.node == node) {
            row.key = Some(key);
        } else if let Some(copy) = rows.pinned.iter_mut().find(|copy| copy.node == node) {
            copy.key = Some(key);
        }
    }

    fn mounted_keys(&self, pane: usize) -> (usize, Vec<KnownKey>, Option<&'static Sticky>) {
        let Some(rows) = &self.panes[pane].rows else {
            return (0, Vec::new(), None);
        };
        let shown = rows.mounted.iter().map(|row| (row.key, row.shown_index));
        (rows.heights.count(), shown.collect(), rows.sticky)
    }

    fn move_rows_by_key(
        &mut self,
        pane: usize,
        heights: Option<Heights>,
        found: &[Option<usize>],
        update: &mut KeyUpdate,
    ) {
        let (base, axis) = (self.panes[pane].way.base, self.panes[pane].way.axis);
        let sticks_to_end = self.panes[pane].end.is_some();
        let Some(rows) = &mut self.panes.all[pane].rows else {
            return;
        };
        let before = rows.heights.count();
        let count = heights.as_ref().map_or(before, Heights::count);
        let mut stay = rows.mounted.iter().zip(found);
        let is_same = stay.all(|(row, found)| *found == Some(row.shown_index));
        let moves_all = count != before && (before == 0 || sticks_to_end);
        if !is_same || (rows.settled && moves_all) {
            rows.move_anchor(found);
            let changed = rows.changed.get_or_insert_with(|| ListChange {
                count: before,
                view: None,
                shifted: 0.0,
                removed: Vec::new(),
            });
            let mounted = std::mem::take(&mut rows.mounted);
            for (mut row, found) in mounted.into_iter().zip(found) {
                let Some(index) = *found else {
                    let own = self
                        .panes
                        .moved
                        .get(row.node)
                        .filter(|_| self.exits.transitions.contains_key(&row.node));
                    let matched = own.and_then(|own| self.motions.first_effect(own));
                    update.ended_scopes.push((row.scope, matched));
                    changed.removed.push(row);
                    continue;
                };
                let lift = self.nodes.lifts[row.node];
                row.origin.get_or_insert(RowOrigin {
                    index: row.shown_index,
                    offset: f64::from(lift[axis as usize]) + base,
                    across: lift[axis.other() as usize],
                });
                if row.shown_index != index {
                    update.moved.push((row.index_signal, index));
                    row.shown_index = index;
                }
                rows.mounted.push(row);
            }
            if rows.heights.is_measured() {
                let mut matched: Vec<(usize, usize)> = (rows.mounted.iter())
                    .filter_map(|row| Some((row.origin?.index, row.shown_index)))
                    .collect();
                matched.sort_unstable();
                rows.heights.remap_measured(heights.as_ref(), &matched);
                rows.trim = true;
            }
            self.pending.regions = true;
            if !self.lists.rekeyed.contains(&pane) {
                self.lists.rekeyed.push(pane);
            }
            self.resize_spacer(pane);
        }
        if let Some(heights) = heights {
            self.set_heights(pane, heights);
        }
    }

    fn matched_rows(&self, pane: usize) -> Vec<MatchedRow> {
        let rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
        let matched = rows.filter_map(|row| {
            let origin = row.origin?;
            Some(MatchedRow {
                node: row.node,
                index: row.shown_index,
                before: origin.index,
                offset: origin.offset,
            })
        });
        let mut matched: Vec<MatchedRow> = matched.collect();
        matched.sort_unstable_by_key(|row| row.index);
        matched
    }

    pub(super) fn apply_list_changes(&mut self, scene: &mut Scene, wanted: &mut Vec<DeferredWork>) {
        for at in 0..self.lists.rekeyed.len() {
            let pane = self.lists.rekeyed[at];
            let axis = self.panes[pane].way.axis;
            let Some(now) = self.list_view(pane) else {
                continue;
            };
            let Some(rows) = &mut self.panes[pane].rows else {
                continue;
            };
            let spacer = rows.spacer;
            let Some(changed) = &mut rows.changed else {
                continue;
            };
            let before = *changed.view.get_or_insert(now);
            let removed = std::mem::take(&mut changed.removed);
            let list = &self.panes[pane];
            let is_held_by_end = list.end.is_some() && !list.way.travel.is_any();
            let start = if is_held_by_end {
                f64::NEG_INFINITY
            } else {
                list.way.travel.least
            };
            let to = self.anchored_offset(pane, before).max(start);
            if to != now.scrolled {
                self.panes[pane].shift_scroll(to - now.scrolled);
                self.shift_exiting_from(spacer, axis, to - now.scrolled);
                self.place_again(pane);
            }
            let shifted = to - before.scrolled;
            let mut rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
            let spring =
                rows.find_map(|row| Some(self.exits.layout_animations.get(&row.node)?.model()));
            if let Some(spring) = spring {
                self.note_spring_in(pane, spring);
            }
            for row in removed {
                self.remove_or_exit(scene, (row.node, row.scope), spacer, wanted);
                self.shift_exiting(row.node, axis, shifted);
            }
            if let Some(rows) = &mut self.panes[pane].rows
                && let Some(changed) = &mut rows.changed
            {
                changed.shifted = shifted;
            }
        }
    }

    fn list_view(&self, pane: usize) -> Option<ListView> {
        let list = &self.panes[pane];
        let [above_rows, _] = self.start_and_room_of_rows(pane)?;
        Some(ListView {
            scrolled: list.way.scrolled,
            extent: list.way.travel.most,
            above_rows,
        })
    }

    fn anchored_offset(&self, pane: usize, before: ListView) -> f64 {
        let list = &self.panes[pane];
        let sticks_to_end = list.end.is_some();
        let from = before.scrolled;
        let is_past_start = from > list.way.travel.least;
        let Some(rows) = (list.rows.as_ref()).filter(|_| is_past_start || sticks_to_end) else {
            return list.way.scrolled;
        };
        let anchor = before.top() + list.anchor_depth();
        let matched = self.matched_rows(pane);
        let anchors: Vec<MatchedRow> = longest_increasing(&matched)
            .into_iter()
            .map(|at| matched[at])
            .collect();
        let now = |row: &MatchedRow| rows.heights.offset(row.index, rows.gap);
        let in_place = |row: &MatchedRow| from + now(row) - row.offset;
        match (
            anchors.iter().rfind(|row| row.offset <= anchor),
            anchors.first(),
        ) {
            (Some(row), _) => in_place(row),
            (None, Some(row)) if sticks_to_end => in_place(row),
            (None, Some(row)) => now(row) + before.above_rows.min(from),
            (None, None) => from,
        }
    }

    pub(super) fn animate_rows(&mut self) {
        for pane in std::mem::take(&mut self.lists.rekeyed) {
            let matched = self.matched_rows(pane);
            let axis = self.panes[pane].way.axis;
            let Some(now) = self.list_view(pane) else {
                continue;
            };
            let to = now.top() + self.overshoot(pane);
            let Some(rows) = &mut self.panes[pane].rows else {
                continue;
            };
            let Some(ListChange {
                count,
                view,
                shifted,
                ..
            }) = rows.changed.take()
            else {
                continue;
            };
            let from = view.map_or(to, ListView::top);
            let (spacer, unshifted) = (rows.spacer, to - from - shifted);
            let offset = |row: &MatchedRow| {
                let now = rows.heights.offset(row.index, rows.gap) - to;
                (row.offset - from - now) as f32
            };
            let offsets: Vec<f32> = matched.iter().map(offset).collect();
            let anchors = longest_increasing(&matched);
            let current = |node: usize| {
                let animated = self.exits.layout_animations.get(&node);
                animated.map_or(0.0, |animated| animated.current_offset(axis))
            };
            let is_grid = rows.heights.columns() > 1;
            let along = |index: usize| {
                if is_grid {
                    return None;
                }
                let after = anchors.partition_point(|at| matched[*at].index < index);
                let next = match (after.checked_sub(1), anchors.get(after)) {
                    (Some(last), None) => {
                        let last = anchors[last];
                        let row = &matched[last];
                        (row.before + index - row.index < count).then_some(last)
                    }
                    (None, Some(next)) => {
                        let row = &matched[*next];
                        (row.before + index >= row.index).then_some(*next)
                    }
                    _ => None,
                };
                next.map(|at| offsets[at] + current(matched[at].node))
            };
            let mut going = Vec::new();
            for row in &rows.mounted {
                let own = matched.iter().position(|matched| matched.node == row.node);
                if let Some(offset) = own.map(|at| offsets[at]) {
                    going.push((row.node, axis, Some(offset)));
                } else {
                    let own = current(row.node);
                    let offset = along(row.shown_index).map(|offset| offset - own);
                    going.push((row.node, axis, offset));
                }
            }
            for row in &mut rows.mounted {
                let origin = row.origin.take().filter(|_| is_grid);
                let now = self.nodes.lifts[row.node][axis.other() as usize];
                let aside = origin.map(|origin| Some(origin.across - now));
                going.extend(aside.map(|offset| (row.node, axis.other(), offset)));
            }
            for (node, axis, offset) in going {
                self.animate_row(node, axis, offset);
            }
            if unshifted != 0.0 {
                self.shift_exiting_from(spacer, axis, unshifted);
            }
        }
    }

    fn animate_row(&mut self, node: usize, axis: Axis, offset: Option<f32>) {
        let frame = self.nodes.frames[node];
        let Some(offset) = offset else {
            let transition = self.exits.transitions.get(&node).copied();
            if let Some(transition) = transition.filter(|_| self.is_in_sight(node, frame)) {
                self.exits.entering.push(transition);
            }
            return;
        };
        let Some(shift) = self
            .exits
            .layout_animations
            .get(&node)
            .filter(|_| offset != 0.0)
        else {
            return;
        };
        let from = offset + shift.current_offset(axis);
        let was = match axis {
            Axis::Horizontal if self.is_mirrored(node) => frame.at(frame.x - from, frame.y),
            Axis::Horizontal => frame.at(frame.x + from, frame.y),
            Axis::Vertical => frame.at(frame.x, frame.y + from),
        };
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            let current = shift.start_from(axis, offset);
            self.exits.moved.push(current);
        }
    }
}
