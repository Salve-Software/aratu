//! Scrolls what the caret is in, so that it stays in sight as it moves.

use aratu_scene::Rect;

use super::{Axis, Host};

/// How far from the edges of a scroll element the caret is kept, along and across the text.
const MARGIN: [f32; 2] = [0.0, 8.0];

impl Host {
    /// Moves the scroll elements around the caret, from the inside out, as little as shows it.
    pub(super) fn reveal_caret(&mut self) {
        let Some((layer, mut caret)) = self.caret_rect() else {
            return;
        };
        let mut index = self.pane_of_layer.get(&layer).copied().unwrap_or(0);
        while index != 0 {
            self.refresh_extent(index);
            let outer = self.panes[index].parent;
            let covered = self.view.1 - self.covered - self.panes[outer].shift[1];
            let pane = &mut self.panes[index];
            if let Some(node) = pane.node {
                let view = self.frames[node];
                let axis = pane.axis;
                let part = |rect: Rect| match axis {
                    Axis::Horizontal => (rect.x, rect.w),
                    Axis::Vertical => (rect.y, rect.h),
                };
                let ((from, length), (start, room)) = (part(caret), part(view));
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
                    self.scroll_dirty = true;
                }
                let gone = (scrolled - pane.base) as f32;
                match axis {
                    Axis::Horizontal => caret.x -= gone,
                    Axis::Vertical => caret.y -= gone,
                }
            } else {
                caret.x += pane.offset[0];
                caret.y += pane.offset[1];
            }
            index = outer;
        }
    }
}
