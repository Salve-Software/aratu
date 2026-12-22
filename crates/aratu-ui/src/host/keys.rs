//! Rows of a list that go with what they show when the list changes, told apart by their keys.

use aratu_reactive::{Effect, Scope, Signal, batch, untrack};
use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::regions::Wanted;
use super::rows::Row;
use super::{Host, with};
use crate::element::lists::Keys;
use crate::heights::Heights;
use crate::transition::Passage;

/// How many rows past the ones mounted, either way, the keys of those are looked for.
const REACH: usize = 512;

/// The index a row showed before its list changed, and how far down the rows it was.
#[derive(Clone, Copy)]
pub(super) struct Was {
    shows: usize,
    at: f64,
}

/// A change of a keyed list whose rows did not set off yet: how many there were, how far it had
/// scrolled, once that is known, and the ones that left.
pub(super) struct Changed {
    count: usize,
    scrolled: Option<f64>,
    gone: Vec<Row>,
}

/// A row that is in the list before and after a change, the indices it had, and how far down the
/// rows it was.
#[derive(Clone, Copy)]
struct Kept {
    node: usize,
    was: Was,
    shows: usize,
}

/// What is left to do outside of the host: the rows that show another index, and the scopes of the
/// ones that left, with what still moves the ones that are seen to go.
#[derive(Default)]
struct Followed {
    moved: Vec<(Signal<usize>, usize)>,
    ended: Vec<(Scope, Option<Effect>)>,
}

/// Has the rows of a list go to where their keys are, before what they show is told of the change.
pub(super) fn follow(pane: usize, heights: Option<Heights>, keys: &Keys) {
    let (count, shown) = with(|host| host.keys_shown(pane));
    let count = heights.as_ref().map_or(count, Heights::count);
    let found = find(&shown, count, &**keys);
    let Followed { moved, ended } = with(|host| host.follow_keys(pane, heights, &found));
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

/// Where the keys of some rows are now, looked for from where they were on outward; `None` for one
/// that is not there.
fn find(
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
    let outward = (1..=REACH).flat_map(|by| [Some(last + by), first.checked_sub(by)]);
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

/// Asks for the keys of the rows that show another index since the last time.
pub(super) fn name_rows() {
    let mut unnamed = with(|host| std::mem::take(&mut host.lists.unnamed));
    for (pane, node, shows) in unnamed.drain(..) {
        if let Some(keys) = with(|host| host.keys_of(pane)) {
            let key = untrack(|| keys(shows));
            with(|host| host.name_row(pane, node, key));
        }
    }
    with(|host| host.lists.unnamed = unnamed);
}

/// The most rows that are in the same order before and after, by their places in `rows`, which are
/// in the order of after: what moved is the others.
fn steady(rows: &[Kept]) -> Vec<usize> {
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

    fn name_row(&mut self, pane: usize, node: usize, key: u64) {
        let rows = self.panes[pane].rows.as_mut();
        let row = rows.and_then(|rows| rows.mounted.iter_mut().find(|row| row.node == node));
        if let Some(row) = row {
            row.key = Some(key);
        }
    }

    /// How many rows a list has, and the keys and the indices of the ones mounted.
    fn keys_shown(&self, pane: usize) -> (usize, Vec<(Option<u64>, usize)>) {
        let Some(rows) = &self.panes[pane].rows else {
            return (0, Vec::new());
        };
        let shown = rows.mounted.iter().map(|row| (row.key, row.shows));
        (rows.heights.count(), shown.collect())
    }

    /// Notes where the rows mounted go in their list as it is now.
    fn follow_keys(
        &mut self,
        pane: usize,
        heights: Option<Heights>,
        found: &[Option<usize>],
    ) -> Followed {
        let mut followed = Followed::default();
        let base = self.panes[pane].base;
        let Some(rows) = &mut self.panes.all[pane].rows else {
            return followed;
        };
        let before = rows.heights.count();
        let count = heights.as_ref().map_or(before, Heights::count);
        let mut stay = rows.mounted.iter().zip(found);
        let is_same = stay.all(|(row, found)| *found == Some(row.shows));
        let is_first = before == 0 && count > 0 && rows.settled;
        if !is_same || is_first {
            let changed = rows.changed.get_or_insert_with(|| Changed {
                count: before,
                scrolled: None,
                gone: Vec::new(),
            });
            let mounted = std::mem::take(&mut rows.mounted);
            for (mut row, found) in mounted.into_iter().zip(found) {
                let Some(shows) = *found else {
                    let own = self.panes.moved[row.node]
                        .filter(|_| self.passing.passages.contains_key(&row.node));
                    let motion = own.and_then(|own| self.motions.by_pane.get(own)?.as_ref());
                    let kept = motion.map(|(effect, _)| *effect);
                    followed.ended.push((row.scope, kept));
                    changed.gone.push(row);
                    continue;
                };
                row.was.get_or_insert(Was {
                    shows: row.shows,
                    at: f64::from(self.nodes.lifts[row.node]) + base,
                });
                if row.shows != shows {
                    followed.moved.push((row.index, shows));
                    row.shows = shows;
                }
                rows.mounted.push(row);
            }
            if let Heights::Measured(measured) = &rows.heights {
                let mut kept: Vec<(usize, usize)> = (rows.mounted.iter())
                    .filter_map(|row| Some((row.was?.shows, row.shows)))
                    .collect();
                kept.sort_unstable();
                rows.heights = Heights::Measured(measured.carried(count, &kept));
                rows.trim = true;
            }
            self.due.regions = true;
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

    /// The rows of a list that were in it before its last change, in the order it has now.
    fn kept(&self, pane: usize) -> Vec<Kept> {
        let rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
        let kept = rows.filter_map(|row| {
            Some(Kept {
                node: row.node,
                was: row.was?,
                shows: row.shows,
            })
        });
        let mut kept: Vec<Kept> = kept.collect();
        kept.sort_unstable_by_key(|row| row.shows);
        kept
    }

    /// Scrolls the lists that changed for what was at their top to stay there, and has the rows
    /// that left them go.
    pub(super) fn settle_keys(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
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
            let to = self.anchored(pane, from).max(0.0);
            if to != scrolled {
                self.panes[pane].scrolled = to;
                self.due.scroll = true;
            }
            let mut rows = self.panes[pane].rows.iter().flat_map(|rows| &rows.mounted);
            let model = rows.find_map(|row| Some(self.passing.shifts.get(&row.node)?.model()));
            if let Some(model) = model {
                self.note_spring_in(pane, model);
            }
            for row in gone {
                self.part_with(scene, (row.node, row.scope), spacer, wanted);
                self.carry_departing(row.node, (to - from) as f32);
            }
        }
    }

    /// How far a list has to be scrolled for the row at its top to stay where it was: as far as it
    /// was at its very top, where what comes in above is meant to be seen.
    fn anchored(&self, pane: usize, from: f64) -> f64 {
        let list = &self.panes[pane];
        let (Some(rows), Some(node), true) = (&list.rows, list.node, from > 0.0) else {
            return list.scrolled;
        };
        let above = f64::from(self.nodes.frames[rows.spacer].y - self.nodes.frames[node].y);
        let top = from - above;
        let kept = self.kept(pane);
        let steady: Vec<Kept> = steady(&kept).into_iter().map(|at| kept[at]).collect();
        let now = |row: &Kept| rows.heights.offset(row.shows, rows.gap);
        match steady.iter().rfind(|row| row.was.at <= top) {
            Some(row) => from + now(row) - row.was.at,
            None => steady.first().map_or(from, |row| now(row) + above),
        }
    }

    /// Has the rows of the lists that changed set off to their places from where they were, along
    /// with the ones that come in at either end, and the ones that are new come.
    pub(super) fn set_off_rows(&mut self) {
        for pane in std::mem::take(&mut self.lists.rekeyed) {
            let kept = self.kept(pane);
            let to = self.panes[pane].scrolled + self.nearer(pane);
            let Some(rows) = &mut self.panes[pane].rows else {
                continue;
            };
            let Some(Changed {
                count, scrolled, ..
            }) = rows.changed.take()
            else {
                continue;
            };
            let from = scrolled.unwrap_or(to);
            let way = |row: &Kept| {
                let now = rows.heights.offset(row.shows, rows.gap) - to;
                (row.was.at - from - now) as f32
            };
            let ways: Vec<f32> = kept.iter().map(way).collect();
            let steady = steady(&kept);
            let aside = |row: &Kept| {
                self.passing
                    .shifts
                    .get(&row.node)
                    .map_or(0.0, |shift| shift.down())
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
                            .passing
                            .shifts
                            .get(&row.node)
                            .map_or(0.0, |shift| shift.down());
                        going.push((row.node, along(row.shows).map(|way| way - own)));
                    }
                }
            }
            for row in &mut rows.mounted {
                row.was = None;
            }
            for (node, way) in going {
                self.set_off_row(node, way);
            }
        }
    }

    /// Has a row go from so far down from its place, or come if it was not there before.
    fn set_off_row(&mut self, node: usize, way: Option<f32>) {
        let frame = self.nodes.frames[node];
        let Some(way) = way else {
            let passage = self.passing.passages.get(&node).copied();
            if let Some(passage) = passage.filter(|_| self.is_in_sight(node, frame)) {
                self.passing.coming.push(passage);
            }
            return;
        };
        let Some(shift) = self.passing.shifts.get(&node).filter(|_| way != 0.0) else {
            return;
        };
        let was = frame.at(frame.x, frame.y + way + shift.down());
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            let aside = shift.lowered(way);
            self.passing.shifted.push(aside);
        }
    }
}

/// Has what is new in a list come from where it is when it is away.
pub(super) fn come_in(coming: Vec<Passage>) {
    for Passage { away, model } in coming {
        away.set(1.0);
        crate::animation::spring(away, 0.0, model);
    }
}
