//! What is seen of what is in an element that clips: all inside of its border, along its corners.

use aratu_scene::{Clip, Radii, Rect, Transform};
use aratu_shell::Insets;

use super::Host;
use super::mirror::mirrored_in;
use super::panes::Pane;

fn clip_along(shown: Rect, radii: Radii, transform: &Transform) -> Clip {
    let seen = transform.bounds(shown);
    let is_turned = transform.matrix[1] != 0.0;
    if radii.are_none() || is_turned {
        return seen.into();
    }
    let (scale, _) = transform.least_scale();
    Clip::rounded(seen, radii.map(|radius| radius * scale))
}

impl Pane {
    pub(super) fn clip_to(&mut self, frame: Rect, radius: f32) {
        let [x, y] = self.place.offset;
        let shown = frame.at(frame.x + x, frame.y + y);
        let own = clip_along(shown, Radii::all(radius), &self.place.transform);
        self.place.clip = Some(self.place.clip.map_or(own, |outer| own.within(&outer)));
    }
}

impl Host {
    pub(super) fn clip_of(&self, node: usize, shown: Rect, transform: &Transform) -> Clip {
        let (inside, radii) = self.inside_of_border(node, shown);
        clip_along(inside, radii, transform)
    }

    pub(super) fn inside_of_border(&self, node: usize, shown: Rect) -> (Rect, Radii) {
        if self.mirror.is_any {
            return self.inside_of_turned_border(node, shown);
        }
        self.inside_as_written(node, shown)
    }

    #[cold]
    #[inline(never)]
    fn inside_of_turned_border(&self, node: usize, shown: Rect) -> (Rect, Radii) {
        let (inside, radii) = self.inside_as_written(node, shown);
        if self.is_mirrored(node) {
            (mirrored_in(shown, inside), radii.mirrored())
        } else {
            (inside, radii)
        }
    }

    #[inline]
    fn inside_as_written(&self, node: usize, shown: Rect) -> (Rect, Radii) {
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
        let radii = self.boxes.styles[node].radii();
        if radii.are_none() {
            return (inside, radii);
        }
        let line = left.min(top).min(right).min(bottom);
        let within = radii.within([shown.w, shown.h]);
        let inner = within.map(|radius| (radius - line).max(0.0));
        (inside, Radii::each(inner))
    }

    fn border_widths(&self, node: usize) -> Insets {
        let own = Insets::all(self.boxes.styles[node].border_width());
        if !self.nodes.noted[node] {
            return own;
        }
        let trim = self.boxes.decorations.get(node);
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
        let own = self.panes.of_node.get(node);
        own.is_some_and(|pane| self.panes[pane].node.is_some())
    }

    #[inline(never)]
    pub(super) fn corners_or_border_changed(&mut self, node: usize) {
        let inside = self.panes.of_node.get(node);
        if let Some(inside) = inside.filter(|_| self.clips(node)) {
            self.place_again(inside);
        }
    }
}
