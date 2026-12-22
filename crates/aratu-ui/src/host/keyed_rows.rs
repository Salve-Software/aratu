//! Lists with keys: rows follow their items when the list changes.

use aratu_reactive::{Effect, Scope, Signal, batch, untrack};
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::dynamic::DeferredWork;
use super::rows::Row;
use super::{Host, with};
use crate::element::lists::Keys;
use crate::heights::Heights;
use crate::transition::TransitionState;

const KEY_SEARCH_WINDOW: usize = 512;

#[derive(Clone, Copy)]
pub(super) struct RowOrigin {
    shows: usize,
    at: f64,
}

pub(super) struct ListChange {
    count: usize,
    scrolled: Option<f64>,
    gone: Vec<Row>,
}

#[derive(Clone, Copy)]
struct MatchedRow {
    node: usize,
    was: RowOrigin,
    shows: usize,
}

#[derive(Default)]
struct KeyUpdate {
    moved: Vec<(Signal<usize>, usize)>,
    ended: Vec<(Scope, Option<Effect>)>,
}

pub(super) fn update_keys(pane: usize, heights: Option<Heights>, keys: &Keys) {
    let (count, shown) = with(|host| host.mounted_keys(pane));
    let count = heights.as_ref().map_or(count, Heights::count);
    let found = find_keys(&shown, count, &**keys);
    let KeyUpdate { moved, ended } = with(|host| host.move_rows_by_key(pane, heights, &found));
    for (scope, kept) in ended {
        match kept {
            Some(kept) => scope.freeze(&[kept]),
            None => scope.dispose(),
        }
    }
    batch(|| {
        moved
            .into_iter()
            .for_each(|(index, shows)| index.set(shows))
    });
}

fn find_keys(
    shown: &[(Option<u64>, usize)],
    count: usize,
    key: &dyn Fn(usize) -> u64,
) -> Vec<Option<usize>> {
    let stays = |(known, shows): &(Option<u64>, usize)| {
        let stays = *shows < count && Some(key(*shows)) == *known;
        stays.then_some(*shows)
    };
    let mut found: Vec<Option<usize>> = shown.iter().map(stays).collect();
    let Some(last) = shown.iter().map(|(_, shows)| *shows).max() else {
        if count > 0 {
            key(0);
        }
        return found;
    };
    let missing = shown.iter().zip(&found).enumerate();
    let missing = missing.filter(|(_, (_, found))| found.is_none());
    let mut sought: FxHashMap<u64, usize> = missing
        .filter_map(|(row, ((known, _), _))| Some(((*known)?, row)))
        .collect();
    let first = shown.iter().map(|(_, shows)| *shows).min().unwrap_or(last);
    let outward = (1..=KEY_SEARCH_WINDOW).flat_map(|by| [Some(last + by), first.checked_sub(by)]);
    for index in (first..=last).chain(outward.flatten()) {
        if sought.is_empty() {
            break;
        }
        if index < count
            && let Some(row) = sought.remove(&key(index))
            && !found.contains(&Some(index))
        {
            found[row] = Some(index);
        }
    }
    found
}

pub(super) fn refresh_keys() {
    let mut unnamed = with(|host| std::mem::take(&mut host.lists.unnamed));
    for (pane, node, shows) in unnamed.drain(..) {
        if let Some(keys) = with(|host| host.keys_of(pane)) {
            let key = untrack(|| keys(shows));
            with(|host| host.set_row_key(pane, node, key));
        }
    }
    with(|host| host.lists.unnamed = unnamed);
}

fn longest_increasing(rows: &[MatchedRow]) -> Vec<usize> {
    let mut best: Vec<(usize, Option<usize>)> = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        let before = (0..at).filter(|other| rows[*other].was.shows < row.was.shows);
        let before = before.max_by_key(|other| best[*other].0);
        best.push((before.map_or(1, |other| best[other].0 + 1), before));
    }
    let longest = (0..best.len()).rev().max_by_key(|at| best[*at].0);
    let mut steady: Vec<usize> = std::iter::successors(longest, |at| best[*at].1).collect();
    steady.reverse();
    steady
}

impl Host {
    fn keys_of(&self, pane: usize) -> Option<Keys> {
        self.panes[pane].rows.as_ref()?.keys.clone()
    }

    fn set_row_key(&mut self, pane: usize, node: usize, key: u64) {
        let rows = self.panes[pane].rows.as_mut();
        let row = rows.and_then(|rows| rows.mounted.iter_mut().find(|row| row.node == node));
        if let Some(row) = row {
            row.key = Some(key);
        }
    }

    fn mounted_keys(&self, pane: usize) -> (usize, Vec<(Option<u64>, usize)>) {
        let Some(rows) = &self.panes[pane].rows else {
            return (0, Vec::new());
        };
        let shown = rows.mounted.iter().map(|row| (row.key, row.shown_index));
        (rows.heights.count(), shown.collect())
    }

    fn move_rows_by_key(
        &mut self,
        pane: usize,
        heights: Option<Heights>,
        found: &[Option<usize>],
    ) -> KeyUpdate {
        let mut followed = KeyUpdate::default();
        let base = self.panes[pane].base;
        let Some(rows) = &mut self.panes.all[pane].rows else {
            return followed;
        };
        let before = rows.heights.count();
        let count = heights.as_ref().map_or(before, Heights::count);
        let mut stay = rows.mounted.iter().zip(found);
        let is_same = stay.all(|(row, found)| *found == Some(row.shown_index));
        let is_first = before == 0 && count > 0 && rows.settled;
        if !is_same || is_first {
            let changed = rows.changed.get_or_insert_with(|| ListChange {
                count: before,
                scrolled: None,
                gone: Vec::new(),
            });
            let mounted = std::mem::take(&mut rows.mounted);
            for (mut row, found) in mounted.into_iter().zip(found) {
                let Some(shows) = *found else {
                    let own = self.panes.moved[row.node]
                        .filter(|_| self.exits.passages.contains_key(&row.node));
                    let motion = own.and_then(|own| self.motions.by_pane.get(own)?.as_ref());
                    let kept = motion.map(|(effect, _)| *effect);
                    followed.ended.push((row.scope, kept));
                    changed.gone.push(row);
                    continue;
                };
                row.was.get_or_insert(RowOrigin {
                    shows: row.shown_index,
                    at: f64::from(self.nodes.lifts[row.node]) + base,
                });
                if row.shown_index != shows {
                    followed.moved.push((row.index, shows));
                    row.shown_index = shows;
                }
                rows.mounted.push(row);
            }
            if let Heights::Measured(measured) = &rows.heights {
                let mut kept: Vec<(usize, usize)> = (rows.mounted.iter())
                    .filter_map(|row| Some((row.was?.shows, row.shown_index)))
                    .collect();
                kept.sort_unstable();
                rows.heights = Heights::Measured(measured.remapped(count, &kept));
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
        followed
    }

    fn matched_rows(&self, pane: usize) -> Vec<MatchedRow> {
        let rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
        let kept = rows.filter_map(|row| {
            Some(MatchedRow {
                node: row.node,
                was: row.was?,
                shows: row.shown_index,
            })
        });
        let mut kept: Vec<MatchedRow> = kept.collect();
        kept.sort_unstable_by_key(|row| row.shows);
        kept
    }

    pub(super) fn apply_list_changes(&mut self, scene: &mut Scene, wanted: &mut Vec<DeferredWork>) {
        for at in 0..self.lists.rekeyed.len() {
            let pane = self.lists.rekeyed[at];
            let scrolled = self.panes[pane].scrolled;
            let Some(rows) = &mut self.panes[pane].rows else {
                continue;
            };
            let spacer = rows.spacer;
            let Some(changed) = &mut rows.changed else {
                continue;
            };
            let from = *changed.scrolled.get_or_insert(scrolled);
            let gone = std::mem::take(&mut changed.gone);
            let to = self.anchored_offset(pane, from).max(0.0);
            if to != scrolled {
                self.panes[pane].scrolled = to;
                self.pending.scroll = true;
            }
            let mut rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
            let model = rows.find_map(|row| Some(self.exits.shifts.get(&row.node)?.model()));
            if let Some(model) = model {
                self.note_spring_in(pane, model);
            }
            for row in gone {
                self.remove_or_exit(scene, (row.node, row.scope), spacer, wanted);
                self.shift_exiting(row.node, (to - from) as f32);
            }
        }
    }

    fn anchored_offset(&self, pane: usize, from: f64) -> f64 {
        let list = &self.panes[pane];
        let (Some(rows), Some(node), true) = (&list.rows, list.node, from > 0.0) else {
            return list.scrolled;
        };
        let above = f64::from(self.nodes.frames[rows.spacer].y - self.nodes.frames[node].y);
        let top = from - above;
        let kept = self.matched_rows(pane);
        let steady: Vec<MatchedRow> = longest_increasing(&kept)
            .into_iter()
            .map(|at| kept[at])
            .collect();
        let now = |row: &MatchedRow| rows.heights.offset(row.shows, rows.gap);
        match steady.iter().rfind(|row| row.was.at <= top) {
            Some(row) => from + now(row) - row.was.at,
            None => steady.first().map_or(from, |row| now(row) + above),
        }
    }

    pub(super) fn animate_rows(&mut self) {
        for pane in std::mem::take(&mut self.lists.rekeyed) {
            let kept = self.matched_rows(pane);
            let to = self.panes[pane].scrolled + self.overshoot(pane);
            let Some(rows) = &mut self.panes[pane].rows else {
                continue;
            };
            let Some(ListChange {
                count, scrolled, ..
            }) = rows.changed.take()
            else {
                continue;
            };
            let from = scrolled.unwrap_or(to);
            let way = |row: &MatchedRow| {
                let now = rows.heights.offset(row.shows, rows.gap) - to;
                (row.was.at - from - now) as f32
            };
            let ways: Vec<f32> = kept.iter().map(way).collect();
            let steady = longest_increasing(&kept);
            let aside = |row: &MatchedRow| {
                self.exits
                    .shifts
                    .get(&row.node)
                    .map_or(0.0, |shift| shift.current_offset())
            };
            let along = |shows: usize| {
                let after = steady.partition_point(|at| kept[*at].shows < shows);
                let next = match (after.checked_sub(1), steady.get(after)) {
                    (Some(last), None) => {
                        let last = steady[last];
                        let row = &kept[last];
                        (row.was.shows + shows - row.shows < count).then_some(last)
                    }
                    (None, Some(next)) => {
                        let row = &kept[*next];
                        (row.was.shows + shows >= row.shows).then_some(*next)
                    }
                    _ => None,
                };
                next.map(|at| ways[at] + aside(&kept[at]))
            };
            let mut going = Vec::new();
            for row in &rows.mounted {
                let own = kept.iter().position(|kept| kept.node == row.node);
                match own.map(|at| ways[at]) {
                    Some(way) => going.push((row.node, Some(way))),
                    None => {
                        let own = self
                            .exits
                            .shifts
                            .get(&row.node)
                            .map_or(0.0, |shift| shift.current_offset());
                        going.push((row.node, along(row.shown_index).map(|way| way - own)));
                    }
                }
            }
            for row in &mut rows.mounted {
                row.was = None;
            }
            for (node, way) in going {
                self.animate_row(node, way);
            }
        }
    }

    fn animate_row(&mut self, node: usize, way: Option<f32>) {
        let frame = self.nodes.frames[node];
        let Some(way) = way else {
            let passage = self.exits.passages.get(&node).copied();
            if let Some(passage) = passage.filter(|_| self.is_in_sight(node, frame)) {
                self.exits.coming.push(passage);
            }
            return;
        };
        let Some(shift) = self.exits.shifts.get(&node).filter(|_| way != 0.0) else {
            return;
        };
        let was = frame.at(frame.x, frame.y + way + shift.current_offset());
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            let aside = shift.start_from(way);
            self.exits.shifted.push(aside);
        }
    }
}

pub(super) fn animate_in(coming: Vec<TransitionState>) {
    for TransitionState {
        away,
        spring: model,
    } in coming
    {
        away.set(1.0);
        crate::animation::spring(away, 0.0, model);
    }
}
