//! Scrolls to make the caret or an element visible.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;
use super::travel::start_and_length;
use super::way::Way;

const REVEAL_MARGIN: [f32; 2] = [0.0, 8.0];

impl Way {
    // Has a part of the content in the view, which something covers from a height on.
    fn reveal(&mut self, part: Rect, view: Rect, covered: f32) -> bool {
        let [from, length] = start_and_length(self.axis, part);
        let [start, room] = start_and_length(self.axis, view);
        let [before, after] = self.content_insets;
        let (start, room) = (start + before, room - before - after);
        let end = match self.axis {
            Axis::Horizontal => start + room,
            Axis::Vertical => (start + room).min(covered).max(start + length),
        };
        let margin = REVEAL_MARGIN[self.axis as usize];
        let margin = margin.min((end - start - length) / 2.0).max(0.0);
        let from = f64::from(from) + self.base;
        let least = from + f64::from(length + margin - end);
        let most = from - f64::from(start + margin);
        let scrolled = self.scrolled.max(least).min(most.max(least));
        let scrolled = self.travel.clamp(scrolled);
        if scrolled == self.scrolled {
            return false;
        }
        self.scrolled = scrolled;
        self.momentum.stop();
        true
    }
}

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
            let covered =
                self.view.1 - self.fields.keyboard_height - self.panes[outer].place.offset[1];
            let pane = &mut self.panes[index];
            if let Some(node) = pane.node {
                let view = self.nodes.frames[node];
                for way in pane.ways_mut() {
                    self.pending.scroll |= way.reveal(part_shown, view, covered);
                    let gone = (way.scrolled - way.base) as f32;
                    match way.axis {
                        Axis::Horizontal => part_shown.x -= gone,
                        Axis::Vertical => part_shown.y -= gone,
                    }
                }
            } else {
                part_shown.x += pane.offset[0];
                part_shown.y += pane.offset[1];
            }
            index = outer;
        }
    }
}
