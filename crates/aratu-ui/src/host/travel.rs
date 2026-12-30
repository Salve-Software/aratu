//! How far a scroll element goes. Its content may rest inside of its edges, under what covers them, so
//! it starts at an offset under zero and ends past the last of the content. A few rows that stick to the
//! end begin further down, and scroll no more than what covers them needs.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::Host;
use super::panes::Pane;
use super::way::{BOTH_AXES, Way};
use crate::Insets;
use crate::element::lists::ScrollSpec;
use crate::element::props::Prop;

#[cfg(test)]
thread_local! {
    pub(crate) static ENDS_FOUND: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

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

impl Pane {
    pub(super) fn forget_end_of_content(&mut self) {
        self.needs_travel = true;
        self.ways_mut().for_each(|way| way.end_of_content = None);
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

    #[inline(never)]
    fn renew_travel(&mut self, index: usize, node: usize) {
        let pane = &self.panes[index];
        let found = |way: &Way| {
            let known = way.end_of_content;
            let (end, travel) = self.end_and_travel(known, (index, node), way, way.content_insets);
            (end, travel, self.viewport_along(index, way.axis))
        };
        let (along, across) = (found(&pane.way), pane.across.as_deref().map(found));
        let pane = &mut self.panes[index];
        let (end, travel, view) = along;
        pane.way.end_of_content = end;
        let by_pages = pane.way.go_on_in(travel, view);
        if by_pages != 0.0 {
            pane.shift_scroll(by_pages);
        }
        pane.way.go_on_searching();
        if let Some((way, (end, travel, view))) = pane.across.as_mut().zip(across) {
            way.end_of_content = end;
            way.scrolled += way.go_on_in(travel, view);
            way.go_on_searching();
        }
    }

    pub(super) fn travel_with(
        &self,
        index: usize,
        node: usize,
        way: &Way,
        insets: [f32; 2],
    ) -> Travel {
        self.end_and_travel(None, (index, node), way, insets).1
    }

    fn end_and_travel(
        &self,
        known: Option<f32>,
        (index, node): (usize, usize),
        way: &Way,
        insets: [f32; 2],
    ) -> (Option<f32>, Travel) {
        let pane = &self.panes[index];
        if pane.only_clips {
            return (None, Travel::default());
        }
        let is_along_rows = way.axis == pane.way.axis;
        let of_all_rows = is_along_rows.then(|| self.measured_overflow(index, node));
        let (end, overflow) = if let Some(overflow) = of_all_rows.flatten() {
            (None, overflow)
        } else {
            let end = known.unwrap_or_else(|| self.end_of_content(node, way.axis));
            let [_, _, width, height] = self.nodes.tree.rect(node);
            let overflow = end - way.axis.component(width, height);
            (Some(end), f64::from(overflow))
        };
        let [before, after] = insets.map(f64::from);
        let is_short_at_end = is_along_rows && pane.end.is_some() && overflow <= 0.0;
        let room = if is_short_at_end {
            f64::from(self.room_above_content(index, node, way.axis))
        } else {
            0.0
        };
        let most = (overflow + after).max(-before);
        let least = (room - before).min(most);
        (end, Travel { least, most })
    }

    fn room_above_content(&self, index: usize, node: usize, axis: Axis) -> f32 {
        let start = |child| {
            let [left, top, ..] = self.nodes.tree.rect(child);
            axis.component(left, top)
        };
        let first = if let Some(rows) = &self.panes[index].rows {
            start(rows.spacer)
        } else {
            let children = self.nodes.tree.children(node);
            let children = children.filter(|child| !self.masks.holds(*child));
            children.map(start).reduce(f32::min).unwrap_or_default()
        };
        let [left, top, ..] = self.nodes.tree.padding(node);
        (first - axis.component(left, top)).max(0.0)
    }

    // Where the last of what is in an element ends, with the padding after it. It may be before the end
    // of the element.
    fn end_of_content(&self, node: usize, axis: Axis) -> f32 {
        #[cfg(test)]
        ENDS_FOUND.set(ENDS_FOUND.get() + 1);
        let end = |child| {
            let [across, down] = self.nodes.tree.end(child);
            axis.component(across, down)
        };
        let children = self.nodes.tree.children(node);
        let children = children.filter(|child| !self.masks.holds(*child));
        let end = children.map(end).fold(0.0, f32::max);
        let [_, _, right, bottom] = self.nodes.tree.padding(node);
        end + axis.component(right, bottom)
    }

    // How much of the element shows its content, past what covers it.
    pub(super) fn open_view(&self, index: usize, way: &Way) -> f32 {
        let [before, after] = way.content_insets;
        (self.viewport_along(index, way.axis) - before - after).max(0.0)
    }
}
