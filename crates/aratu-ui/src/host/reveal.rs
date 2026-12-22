//! Scrolls what something is in, so that it is in sight: the caret as it moves, and elements.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;

/// How far from the edges of a scroll element what is shown is kept, along and across the text.
const MARGIN: [f32; 2] = [0.0, 8.0];

impl Host {
    pub(super) fn reveal_caret(&mut self) {
        if let Some((layer, caret)) = self.caret_rect() {
            let pane = self.panes.of_layer.get(&layer).copied().unwrap_or(0);
            self.reveal_in(pane, caret);
        }
    }

    /// RegionMoves the scroll elements around a part of a pane, from the inside out, as little as shows it.
    pub(super) fn reveal_in(&mut self, pane: usize, mut part_shown: Rect) {
        let mut index = pane;
        while index != 0 {
            self.refresh_extent(index);
            let outer = self.panes[index].parent;
            let covered = self.view.1 - self.fields.covered - self.panes[outer].shift[1];
            let pane = &mut self.panes[index];
            if let Some(node) = pane.node {
                let view = self.nodes.frames[node];
                let axis = pane.axis;
                let part = |rect: Rect| match axis {
                    Axis::Horizontal => (rect.x, rect.w),
                    Axis::Vertical => (rect.y, rect.h),
                };
                let ((from, length), (start, room)) = (part(part_shown), part(view));
                let end = match axis {
                    Axis::Horizontal => start + room,
                    Axis::Vertical => (start + room).min(covered).max(start + length),
                };
                let margin = axis.component(MARGIN[0], MARGIN[1]);
                let margin = margin.min((end - start - length) / 2.0).max(0.0);
                let from = f64::from(from) + pane.base;
                let least = from + f64::from(length + margin - end);
                let most = from - f64::from(start + margin);
                let scrolled = pane.scrolled.max(least).min(most.max(least));
                let scrolled = scrolled.clamp(0.0, pane.extent);
                if scrolled != pane.scrolled {
                    pane.scrolled = scrolled;
                    pane.momentum.stop();
                    self.due.scroll = true;
                }
                let gone = (scrolled - pane.base) as f32;
                match axis {
                    Axis::Horizontal => part_shown.x -= gone,
                    Axis::Vertical => part_shown.y -= gone,
                }
            } else {
                part_shown.x += pane.offset[0];
                part_shown.y += pane.offset[1];
            }
            index = outer;
        }
    }
}
