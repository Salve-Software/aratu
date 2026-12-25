//! Scrolls to make the caret or an element visible.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;

const REVEAL_MARGIN: [f32; 2] = [0.0, 8.0];

impl Host {
    pub(super) fn reveal_caret(&mut self) {
        if let Some((layer, caret)) = self.caret_rect() {
            let pane = self.panes.of_layer.get(layer).unwrap_or(0);
            self.reveal_rect(pane, caret);
        }
    }

    pub(super) fn reveal_rect(&mut self, pane: usize, mut part_shown: Rect) {
        let mut index = pane;
        while index != 0 {
            self.refresh_travel(index);
            let outer = self.panes[index].parent;
            let covered = self.view.1 - self.fields.keyboard_height - self.panes[outer].origin[1];
            let pane = &mut self.panes[index];
            if let Some(node) = pane.node {
                let view = self.nodes.frames[node];
                let axis = pane.way.axis;
                let part = |rect: Rect| match axis {
                    Axis::Horizontal => (rect.x, rect.w),
                    Axis::Vertical => (rect.y, rect.h),
                };
                let ((from, length), (start, room)) = (part(part_shown), part(view));
                let [before, after] = pane.way.content_insets;
                let (start, room) = (start + before, room - before - after);
                let end = match axis {
                    Axis::Horizontal => start + room,
                    Axis::Vertical => (start + room).min(covered).max(start + length),
                };
                let margin = axis.component(REVEAL_MARGIN[0], REVEAL_MARGIN[1]);
                let margin = margin.min((end - start - length) / 2.0).max(0.0);
                let from = f64::from(from) + pane.way.base;
                let least = from + f64::from(length + margin - end);
                let most = from - f64::from(start + margin);
                let scrolled = pane.way.scrolled.max(least).min(most.max(least));
                let scrolled = pane.way.travel.clamp(scrolled);
                if scrolled != pane.way.scrolled {
                    pane.way.scrolled = scrolled;
                    pane.way.momentum.stop();
                    self.pending.scroll = true;
                }
                let gone = (scrolled - pane.way.base) as f32;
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
