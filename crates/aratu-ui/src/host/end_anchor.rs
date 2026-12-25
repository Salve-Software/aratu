//! Scroll elements that show their end first, and follow it.

use super::Host;
use super::panes::Pane;

const SUBPIXEL_TOLERANCE: f64 = 1.0;

pub(super) struct EndAnchor {
    is_at_end: bool,
    scrolled: f64,
    extent: f64,
    room: Option<f32>,
}

impl Default for EndAnchor {
    fn default() -> Self {
        Self {
            is_at_end: true,
            scrolled: 0.0,
            extent: f64::INFINITY,
            room: None,
        }
    }
}

impl EndAnchor {
    fn is_reached_at(&self, scrolled: f64) -> bool {
        scrolled >= self.extent - SUBPIXEL_TOLERANCE
    }
}

impl Pane {
    // Content that comes above what is in sight moves the offset, and is not a scroll.
    pub(super) fn shift_scroll(&mut self, by: f64) {
        self.way.scrolled += by;
        if let Some(end) = &mut self.end {
            end.scrolled += by;
        }
        if let Some(rows) = &mut self.rows {
            rows.anchor.shift(by);
        }
    }

    // How far below the top of the view is the point that stays in place as rows change.
    pub(super) fn anchor_depth(&self) -> f64 {
        let room = self.end.as_ref().and_then(|end| end.room);
        room.map_or(0.0, |room| (f64::from(room) - SUBPIXEL_TOLERANCE).max(0.0))
    }
}

impl Host {
    fn room_to_the_end(&self, index: usize, node: usize) -> f32 {
        let [_, _, right, bottom] = self.nodes.tree.padding(node);
        let way = &self.panes[index].way;
        self.open_view(index, way) - way.axis.component(right, bottom)
    }

    pub(super) fn note_whether_at_end(&mut self, index: usize, node: usize) {
        if self.panes[index].end.is_none() {
            return;
        }
        let room = self.room_to_the_end(index, node);
        let Pane {
            end: Some(end),
            way,
            ..
        } = &mut self.panes[index]
        else {
            return;
        };
        end.extent = way.travel.most;
        end.is_at_end = end.is_reached_at(way.scrolled);
        end.scrolled = way.scrolled;
        end.room = Some(room);
    }

    pub(super) fn follow_end(&mut self, index: usize, node: usize) {
        if self.panes[index].end.is_none() {
            return;
        }
        let room = self.room_to_the_end(index, node);
        let is_dragged = self.is_dragged(index);
        let pane = &mut self.panes[index];
        let Some(end) = &mut pane.end else {
            return;
        };
        if pane.way.scrolled < end.scrolled {
            end.is_at_end = false;
        } else if pane.way.scrolled > end.scrolled {
            end.is_at_end = end.is_reached_at(pane.way.scrolled);
        }
        let wider = end.room.map_or(0.0, |before| f64::from(room - before));
        let followed = if end.is_at_end {
            pane.way.travel.most
        } else {
            pane.way.scrolled - wider
        };
        if !is_dragged {
            pane.way.scrolled = pane.way.travel.clamp(followed);
        }
        end.scrolled = pane.way.scrolled;
        end.extent = pane.way.travel.most;
        end.room = Some(room);
    }
}
