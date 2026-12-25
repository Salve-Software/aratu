//! What is seen of what is in an element that clips: all inside of its border, along its corners.

use aratu_scene::{Clip, Rect, Transform};
use aratu_shell::Insets;

use super::Host;

impl Host {
    pub(super) fn clip_of(&self, node: usize, shown: Rect, transform: &Transform) -> Clip {
        let style = &self.boxes.styles[node];
        let edge = |width: f32| {
            if width > 0.0 {
                (width * self.view.2).round().max(1.0) / self.view.2
            } else {
                0.0
            }
        };
        let borders = self.border_widths(node);
        let [left, top] = [borders.left, borders.top].map(edge);
        let [right, bottom] = [borders.right, borders.bottom].map(edge);
        let inside = Rect::new(
            shown.x + left,
            shown.y + top,
            (shown.w - left - right).max(0.0),
            (shown.h - top - bottom).max(0.0),
        );
        let seen = transform.bounds(inside);
        let radius = style.corner_radius() - left.min(top).min(right).min(bottom);
        let is_turned = transform.matrix[1] != 0.0;
        if radius <= 0.0 || is_turned {
            return seen.into();
        }
        Clip::rounded(seen, radius * transform.scale(), style.rounded())
    }

    fn border_widths(&self, node: usize) -> Insets {
        let own = Insets::all(self.boxes.styles[node].border_width());
        if !self.nodes.noted[node] {
            return own;
        }
        let trim = self.boxes.decorations.get(&node);
        trim.map_or(own, |trim| {
            trim.border_widths().fold(own, |widest, widths| Insets {
                top: widest.top.max(widths.top),
                right: widest.right.max(widths.right),
                bottom: widest.bottom.max(widths.bottom),
                left: widest.left.max(widths.left),
            })
        })
    }

    pub(super) fn clips(&self, node: usize) -> bool {
        let own = self.panes.of_node[node];
        own.is_some_and(|pane| self.panes[pane].node.is_some())
    }

    pub(super) fn corners_or_border_changed(&mut self, node: usize) {
        self.pending.scroll |= self.clips(node);
    }
}
