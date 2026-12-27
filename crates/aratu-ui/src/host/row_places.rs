//! Where the rows of a list are in the window, for one that a finger carries over the others.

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
    top: f64,
}

impl RowPlaces<'_> {
    fn top_of(&self, index: usize) -> f64 {
        self.top + self.rows.heights.offset(index, self.rows.gap)
    }

    fn index_at(&self, from: usize, top: f64) -> usize {
        let Rows { heights, gap, .. } = self.rows;
        let height = |index| f64::from(heights.height(index));
        let (mut to, mut passed) = (from, top - self.top_of(from));
        let is_below = passed > 0.0;
        while is_below && to + 1 < heights.count() && passed > PASSED * height(to + 1) {
            to += 1;
            passed -= height(to) + f64::from(*gap);
        }
        while !is_below && to > 0 && -passed > PASSED * height(to - 1) {
            to -= 1;
            passed += height(to) + f64::from(*gap);
        }
        to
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

    fn row_places(&self, list: NodeRef) -> Option<RowPlaces<'_>> {
        let frame = self.window_frame(list)?;
        let pane = &self.panes[self.panes.of_node.get(list.node)?];
        let rows = pane.rows.as_deref()?;
        let above = self.nodes.frames[rows.spacer].y - self.nodes.frames[list.node].y;
        let top = f64::from(frame.y + above) - pane.way.scrolled;
        Some(RowPlaces { rows, top })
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
        let whole = host.frame_for_app(host.window_frame(row)?);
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

pub(crate) fn row_count(list: ElementRef) -> usize {
    of_list(list, |places| places.rows.heights.count()).unwrap_or(0)
}

pub(crate) fn top_of_row(list: ElementRef, index: usize) -> Option<f32> {
    of_list(list, |places| places.top_of(index) as f32)
}

pub(crate) fn index_for_row(list: ElementRef, from: usize, top_in_window: f32) -> usize {
    of_list(list, |places| {
        places.index_at(from, f64::from(top_in_window))
    })
    .unwrap_or(from)
}

pub(crate) fn scroll_rows(list: ElementRef, by: f32) -> bool {
    let Some(list) = list.target() else {
        return false;
    };
    with(|host| {
        let pane = host.scroller_of(list);
        pane.is_some_and(|pane| host.scroll(pane, host.panes[pane].way.axis, by))
    })
}

pub(crate) fn finish_moving(row: NodeRef) {
    let shifts = read(|host| host.layout_shifts(row));
    for shift in shifts.into_iter().flatten() {
        stop_animation(shift);
        shift.set(0.0);
    }
}
