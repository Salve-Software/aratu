//! Where the rows of a list are in the app, for one that a finger carries over the others.

use aratu_layout::Axis;
use aratu_reactive::{Signal, untrack};
use aratu_scene::{Radii, Rect, Rgba};

use super::environment::window_color;
use super::nodes::NodeRef;
use super::rows::Rows;
use super::{Host, read, with};
use crate::animation::stop_animation;
use crate::element_ref::ElementRef;

// How much of a row has to be passed. Past the middle, or a finger that trembles there would have
// the two rows change places again and again.
const PASSED: f64 = 0.6;

struct RowPlaces<'a> {
    rows: &'a Rows,
    axis: Axis,
    first: f64,
    is_turned: bool,
}

impl RowPlaces<'_> {
    fn length_of(&self, index: usize) -> f64 {
        f64::from(self.rows.heights.height(index))
    }

    fn start_of(&self, index: usize) -> f64 {
        let offset = self.rows.heights.offset(index, self.rows.gap);
        if self.is_turned {
            self.first - offset - self.length_of(index)
        } else {
            self.first + offset
        }
    }

    fn index_at(&self, from: usize, start: f64) -> usize {
        let (count, gap) = (self.rows.heights.count(), f64::from(self.rows.gap));
        let way = start - self.start_of(from);
        let (mut to, mut passed) = (from, if self.is_turned { -way } else { way });
        let is_after = passed > 0.0;
        while is_after && to + 1 < count && passed > PASSED * self.length_of(to + 1) {
            to += 1;
            passed -= self.length_of(to) + gap;
        }
        while !is_after && to > 0 && -passed > PASSED * self.length_of(to - 1) {
            to -= 1;
            passed += self.length_of(to) + gap;
        }
        to
    }

    fn index_to_enter(&self, start: f64, length: f32) -> usize {
        let Rows { heights, gap, .. } = self.rows;
        let gone = if self.is_turned {
            self.first - start - f64::from(length)
        } else {
            start - self.first
        };
        if gone <= 0.0 || heights.count() == 0 {
            return 0;
        }
        let (at, _) = heights.visible(gone, gone, *gap);
        let at = at.min(heights.count() - 1);
        let middle = heights.offset(at, *gap) + self.length_of(at) / 2.0;
        at + usize::from(gone > middle)
    }
}

// What a row stands on: a card that takes most of it, or all of it with the color behind.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Ground {
    pub(crate) row: Rect,
    pub(crate) card: Rect,
    pub(crate) radii: Radii,
    pub(crate) color: Rgba,
}

impl Ground {
    pub(crate) fn is_whole_row(&self) -> bool {
        self.card == Rect::new(0.0, 0.0, self.row.w, self.row.h)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct UnderCopy {
    pub(crate) axis: Axis,
    pub(crate) list_ends: [f32; 2],
    pub(crate) row_ends: [f32; 2],
    pub(crate) index_there: usize,
}

impl Host {
    fn card_in(&self, row: usize) -> Option<usize> {
        let area = |node: usize| self.nodes.frames[node].w * self.nodes.frames[node].h;
        let takes_most = |node: &usize| area(*node) > area(row) / 2.0;
        let mut node = row;
        while self.boxes.styles[node].fill.0[3] != u8::MAX {
            node = self.nodes.tree.children(node).find(takes_most)?;
        }
        Some(node)
    }

    fn room_with_margins_of(&self, row: NodeRef) -> Option<Rect> {
        let frame = self.frame_for_app(self.window_frame(row)?);
        let [left, top, ..] = self.nodes.tree.rect(row.node);
        let [right, bottom] = self.nodes.tree.end(row.node);
        let is_laid_out = right.is_finite() && bottom.is_finite();
        let room = Rect::new(frame.x - left, frame.y - top, right, bottom);
        Some(if is_laid_out { room } else { frame })
    }

    fn row_places(&self, list: NodeRef) -> Option<RowPlaces<'_>> {
        let frame = self.frame_for_app(self.window_frame(list)?);
        let index = self.panes.of_node.get(list.node)?;
        let pane = &self.panes[index];
        let rows = pane.rows.as_deref()?;
        let [before, _] = self.start_and_room_of_rows(index)?;
        let (axis, gone) = (pane.way.axis, before - pane.way.scrolled);
        let is_turned = self.runs_against_the_app(index, axis);
        let first = if is_turned {
            f64::from(frame.x + frame.w) - gone
        } else {
            f64::from(axis.component(frame.x, frame.y)) + gone
        };
        Some(RowPlaces {
            rows,
            axis,
            first,
            is_turned,
        })
    }
}

fn of_list<T>(list: ElementRef, read: impl FnOnce(&RowPlaces<'_>) -> T) -> Option<T> {
    let list = list.target()?;
    with(|host| host.row_places(list).map(|places| read(&places)))
}

pub(crate) fn row_of(list: ElementRef, index: Signal<usize>) -> Option<NodeRef> {
    let list = list.target()?;
    read(|host| {
        let mounted = &host.row_places(list)?.rows.mounted;
        let row = mounted.iter().find(|row| row.index_signal == index)?;
        Some(host.node_ref(row.node))
    })
}

pub(crate) fn ground_of(row: NodeRef) -> Option<Ground> {
    let behind = read(|host| host.color_behind(Some(row.node)));
    let behind = behind.over(untrack(window_color));
    read(|host| {
        let whole = host.room_with_margins_of(row)?;
        let card = host.card_in(row.node).map(|card| host.node_ref(card));
        let around = card.and_then(|card| host.window_frame(card));
        let around = around.map(|around| host.frame_for_app(around));
        let style = card.map(|card| host.boxes.styles[card.node]);
        let frame = around.unwrap_or(whole);
        Some(Ground {
            row: whole,
            card: Rect::new(frame.x - whole.x, frame.y - whole.y, frame.w, frame.h),
            radii: style.map_or(Radii::NONE, |style| style.radii()),
            color: style.map_or(behind, |style| style.fill),
        })
    })
}

pub(crate) fn axis_of(list: ElementRef) -> Option<Axis> {
    of_list(list, |places| places.axis)
}

pub(crate) fn row_count(list: ElementRef) -> usize {
    of_list(list, |places| places.rows.heights.count()).unwrap_or(0)
}

pub(crate) fn runs_against_the_app(list: ElementRef) -> bool {
    let is_turned = |host: &Host| {
        let pane = host.scroller_of(list.target()?)?;
        Some(host.runs_against_the_app(pane, Axis::Horizontal))
    };
    read(is_turned).unwrap_or(false)
}

fn of_rows<T>(list: ElementRef, read_it: impl FnOnce(Axis, &Rows) -> T) -> Option<T> {
    let list = list.target()?;
    read(|host| {
        let pane = &host.panes[host.scroller_of(list)?];
        Some(read_it(pane.way.axis, pane.rows.as_deref()?))
    })
}

pub(crate) fn are_side_by_side(list: ElementRef) -> bool {
    of_rows(list, |axis, _| axis == Axis::Horizontal).unwrap_or(false)
}

pub(crate) fn corner_of_row(list: ElementRef, index: usize) -> Option<[f32; 2]> {
    let list = list.target()?;
    read(|host| {
        let places = host.row_places(list)?;
        let rows = host.window_frame(host.node_ref(places.rows.spacer))?;
        let Rect { x, y, .. } = host.frame_for_app(rows);
        let is_there = index < places.rows.heights.count();
        is_there.then(|| {
            let start = places.start_of(index) as f32;
            match places.axis {
                Axis::Horizontal => [start, y],
                Axis::Vertical => [x, start],
            }
        })
    })
}

pub(crate) fn under_copy(list: ElementRef, index: usize, copy: Rect) -> Option<UnderCopy> {
    let list = list.target()?;
    read(|host| {
        let places = host.row_places(list)?;
        if index >= places.rows.heights.count() {
            return None;
        }
        let along = |[x, y]: [f32; 2]| places.axis.component(x, y);
        let Rect { x, y, w, h } = host.frame_for_app(host.window_frame(list)?);
        let start = places.start_of(index);
        Some(UnderCopy {
            axis: places.axis,
            list_ends: [[x, y], [x + w, y + h]].map(along),
            row_ends: [start, start + places.length_of(index)].map(|side| side as f32),
            index_there: places.index_at(index, f64::from(along([copy.x, copy.y]))),
        })
    })
}

pub(crate) fn index_to_enter(list: ElementRef, row: Rect) -> usize {
    of_list(list, |places| {
        let start = places.axis.component(row.x, row.y);
        places.index_to_enter(f64::from(start), places.axis.component(row.w, row.h))
    })
    .unwrap_or(0)
}

pub(crate) fn key_at(list: ElementRef, index: usize) -> Option<u64> {
    let list = list.target()?;
    let keys = read(|host| host.keys_of(host.scroller_of(list)?))?;
    Some(untrack(|| keys(index)))
}

pub(crate) fn index_of_key(list: ElementRef, key: u64) -> Option<usize> {
    let keys = read(|host| host.keys_of(host.scroller_of(list.target()?)?))?;
    untrack(|| (0..row_count(list)).find(|index| keys(*index) == key))
}

pub(crate) fn keep_mounted(list: ElementRef, index: Option<Signal<usize>>) {
    with(|host| {
        let pane = list.target().and_then(|list| host.scroller_of(list));
        if let Some(rows) = pane.and_then(|pane| host.panes[pane].rows.as_mut()) {
            rows.held = index;
        }
    });
}

pub(crate) fn finish_moving(row: NodeRef) {
    let shifts = read(|host| host.layout_shifts(row));
    for shift in shifts.into_iter().flatten() {
        stop_animation(shift);
        shift.set(0.0);
    }
}
