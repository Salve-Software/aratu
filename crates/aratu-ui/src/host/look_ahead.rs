//! What is mounted and written past the ends of scroll views, for a backend that draws it before it
//! comes in sight (ADR-0078). The frame that opens a scroll view goes without, and then rows come a
//! few in each.

use std::ops::Range;

use aratu_layout::Axis;

use super::{Host, with};

const ROWS_IN_A_FRAME: usize = 4;

#[derive(Default)]
pub(super) struct LookAhead {
    distance: [f32; 2],
    has_opened: bool,
    pub(super) is_behind: bool,
    pub(super) is_due: bool,
    grown_lists: Vec<usize>,
}

impl LookAhead {
    // The next version of an app is in the same window, which does not tell its size again.
    pub(super) fn go_as_far_as(&mut self, before: &Self) {
        self.distance = before.distance;
    }

    pub(super) fn begin_frame(&mut self) {
        self.is_due = self.is_behind;
        self.is_behind &= self.has_opened;
        self.grown_lists.clear();
    }

    pub(super) fn end_frame(&mut self) {
        self.has_opened = false;
    }

    pub(super) fn wait_for_scroll_view(&mut self) {
        self.has_opened = true;
        self.is_behind = self.distance != [0.0; 2];
    }

    pub(super) fn along(&self, axis: Axis) -> f32 {
        if self.has_opened {
            0.0
        } else {
            axis.component(self.distance[0], self.distance[1])
        }
    }
}

impl Host {
    pub(super) fn as_far_as_drawn(&self, index: usize, near: Range<usize>) -> Range<usize> {
        let distance = f64::from(self.look.along(self.panes[index].way.axis));
        if distance == 0.0 {
            return near;
        }
        let drawn = self.rows_within(index, distance);
        drawn.map_or(near.clone(), |drawn| {
            near.start.min(drawn.start)..near.end.max(drawn.end)
        })
    }

    pub(super) fn rows_ahead(&mut self, index: usize, near: Range<usize>) -> Range<usize> {
        let wanted = self.as_far_as_drawn(index, near.clone());
        if wanted == near {
            return near;
        }
        let mounted = self.panes[index].rows.iter().flat_map(|rows| &rows.mounted);
        let there = mounted
            .map(|row| row.shown_index)
            .filter(|shown| wanted.contains(shown));
        let there = there.fold(near, |all, shown| {
            all.start.min(shown)..all.end.max(shown + 1)
        });
        let grown = if self.look.grown_lists.contains(&index) || there == wanted {
            there
        } else {
            self.look.grown_lists.push(index);
            let first = there.start.saturating_sub(ROWS_IN_A_FRAME);
            let last = there.end + ROWS_IN_A_FRAME;
            first.max(wanted.start)..last.min(wanted.end)
        };
        self.look.is_behind |= grown != wanted;
        grown
    }
}

pub(crate) fn set_distance(distance: [f32; 2]) {
    with(|host| {
        let before = std::mem::replace(&mut host.look.distance, distance);
        host.look.is_behind |= before != distance;
    });
}
