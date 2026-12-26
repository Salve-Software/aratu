//! How far a scroll element goes. Its content may rest inside of its edges, under what covers them, so
//! it starts at an offset under zero and ends past the last of the content.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;
use super::way::{BOTH_AXES, Way};
use crate::Insets;
use crate::element::lists::ScrollSpec;
use crate::element::props::Prop;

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
    pub(super) fn goes_along(&self, axis: Axis) -> bool {
        !self.only_clips && (axis == self.axis || self.goes_both_ways)
    }

    pub(super) fn is_followed(&self) -> bool {
        let has_thumb = self.indicator.is_some() || self.indicator_across.is_some();
        let tells = self.position.is_some() || self.position_across.is_some();
        has_thumb || tells || self.rows.is_some() || self.pull.is_some() || !self.watches.is_empty()
    }

    pub(super) fn insets_along(&self, axis: Axis) -> [f32; 2] {
        let fixed = self.content_insets.as_ref().and_then(Prop::fixed);
        insets_along(axis, fixed.unwrap_or_default())
    }

    pub(super) fn starts_at(&self) -> [f64; 2] {
        BOTH_AXES.map(|axis| {
            let [before, _] = self.insets_along(axis);
            f64::from(if self.goes_along(axis) { -before } else { 0.0 })
        })
    }
}

impl Host {
    pub(super) fn set_content_insets(&mut self, index: usize, insets: Insets) {
        let pane = &mut self.panes[index];
        let is_same = |way: &Way| way.content_insets == insets_along(way.axis, insets);
        if pane.ways().all(is_same) {
            return;
        }
        let by = pane.way.set_insets(insets_along(pane.way.axis, insets));
        pane.shift_scroll(by);
        if let Some(across) = &mut pane.across {
            let by = across.set_insets(insets_along(across.axis, insets));
            across.scrolled += by;
        }
        pane.needs_travel = true;
        self.place_again(index);
    }

    pub(super) fn refresh_travel(&mut self, index: usize) {
        if let Some(node) = self.panes[index].node
            && std::mem::take(&mut self.panes[index].needs_travel)
        {
            self.renew_travel(index, node);
        }
    }

    fn renew_travel(&mut self, index: usize, node: usize) {
        let pane = &self.panes[index];
        let travel = |way: &Way| self.travel_with(index, node, way, way.content_insets);
        let (travel, across) = (travel(&pane.way), pane.across.as_deref().map(travel));
        let pane = &mut self.panes[index];
        pane.way.travel = travel;
        if let Some((way, travel)) = pane.across.as_mut().zip(across) {
            way.travel = travel;
        }
    }

    pub(super) fn travel_with(
        &self,
        index: usize,
        node: usize,
        way: &Way,
        insets: [f32; 2],
    ) -> Travel {
        let pane = &self.panes[index];
        if pane.only_clips {
            return Travel::default();
        }
        let is_along_rows = way.axis == pane.way.axis;
        let measured = is_along_rows.then(|| self.measured_overflow(index, node));
        let overflow = measured.flatten();
        let overflow = overflow.unwrap_or_else(|| self.overflow(node, way.axis));
        let [before, after] = insets.map(f64::from);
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
    pub(super) fn open_view(&self, index: usize, way: &Way) -> f32 {
        let [before, after] = way.content_insets;
        (self.viewport_along(index, way.axis) - before - after).max(0.0)
    }
}
