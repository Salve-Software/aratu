//! Where the rows of a list are in the window, for one that a finger carries over the others.

use aratu_reactive::{Signal, untrack};
use aratu_scene::Rgba;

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

impl Host {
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

pub(crate) fn color_behind(row: NodeRef) -> Rgba {
    let painted = read(|host| host.color_behind(Some(row.node)));
    painted.over(untrack(window_color))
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
