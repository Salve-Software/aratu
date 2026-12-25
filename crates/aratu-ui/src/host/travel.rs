//! How far a scroll element goes. Its content may rest inside of its edges, under what covers them, so
//! it starts at an offset under zero and ends past the last of the content.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;
use crate::Insets;
use crate::element::lists::ScrollSpec;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Travel {
    pub(super) least: f64,
    pub(super) most: f64,
}

impl Travel {
    pub(super) fn clamp(self, scrolled: f64) -> f64 {
        scrolled.clamp(self.least, self.most)
    }

    pub(super) fn length(self) -> f64 {
        self.most - self.least
    }

    pub(super) fn is_any(self) -> bool {
        self.most > self.least
    }
}

fn insets_along(axis: Axis, insets: Insets) -> [f32; 2] {
    match axis {
        Axis::Horizontal => [insets.left, insets.right],
        Axis::Vertical => [insets.top, insets.bottom],
    }
}

pub(super) fn start_and_length(axis: Axis, rect: Rect) -> [f32; 2] {
    match axis {
        Axis::Horizontal => [rect.x, rect.w],
        Axis::Vertical => [rect.y, rect.h],
    }
}

impl ScrollSpec {
    pub(super) fn start(&self) -> (Axis, f64) {
        let insets = self.content_insets.fixed().unwrap_or_default();
        let [before, _] = insets_along(self.axis, insets);
        (self.axis, f64::from(-before))
    }
}

impl Host {
    pub(super) fn set_content_insets(&mut self, index: usize, insets: Insets) {
        let pane = &mut self.panes[index];
        let insets = insets_along(pane.way.axis, insets);
        if pane.way.content_insets == insets {
            return;
        }
        let is_at_start = pane.way.scrolled <= pane.way.travel.least;
        let least = -f64::from(insets[0]);
        pane.way.content_insets = insets;
        pane.way.travel = Travel {
            least,
            most: pane.way.travel.most.max(least),
        };
        if is_at_start {
            pane.shift_scroll(least - pane.way.scrolled);
        }
        pane.needs_travel = true;
        self.pending.scroll = true;
    }

    pub(super) fn refresh_travel(&mut self, index: usize) {
        if let Some(node) = self.panes[index].node
            && std::mem::take(&mut self.panes[index].needs_travel)
        {
            self.panes[index].way.travel = self.travel_now(index, node);
        }
    }

    pub(super) fn travel_now(&self, index: usize, node: usize) -> Travel {
        let pane = &self.panes[index];
        if pane.only_clips {
            return Travel::default();
        }
        let measured = self.measured_overflow(index, node);
        let overflow = measured.unwrap_or_else(|| self.overflow(node, pane.way.axis));
        let [before, after] = pane.way.content_insets.map(f64::from);
        Travel {
            least: -before,
            most: (overflow + after).max(-before),
        }
    }

    // By how much the content goes past the end of the element, or how much room it leaves there.
    fn overflow(&self, node: usize, axis: Axis) -> f64 {
        let end = |child| {
            let [across, down] = self.nodes.tree.end(child);
            axis.component(across, down)
        };
        let children = self.nodes.tree.children(node);
        let children = children.filter(|child| !self.masks.holds(*child));
        let end = children.map(end).fold(0.0, f32::max);
        let [_, _, width, height] = self.nodes.tree.rect(node);
        let [_, _, right, bottom] = self.nodes.tree.padding(node);
        let (padding, size) = (axis.component(right, bottom), axis.component(width, height));
        f64::from(end + padding - size)
    }

    // How much of the element shows its content, past what covers it.
    pub(super) fn open_view(&self, index: usize) -> f32 {
        let [before, after] = self.panes[index].way.content_insets;
        (self.viewport_axis(index) - before - after).max(0.0)
    }
}
