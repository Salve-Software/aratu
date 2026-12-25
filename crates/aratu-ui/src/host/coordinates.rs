//! The position of the panes in the window, and conversions between their coordinates.

use aratu_layout::Axis;
use aratu_scene::{Rect, Scene, ScrollView, Transform};

use super::nodes::NodeRef;
use super::panes::Pane;
use super::{Host, with};
use crate::element::lists::KeyboardDismiss;

impl Host {
    fn extent(&self, node: usize, axis: Axis) -> f64 {
        let end = |child| {
            let [across, down] = self.nodes.tree.end(child);
            axis.component(across, down)
        };
        let end = self.nodes.tree.children(node).map(end).fold(0.0, f32::max);
        let [_, _, width, height] = self.nodes.tree.rect(node);
        let [_, _, right, bottom] = self.nodes.tree.padding(node);
        let (padding, size) = (axis.component(right, bottom), axis.component(width, height));
        f64::from((end + padding - size).max(0.0))
    }

    pub(super) fn apply_panes(&mut self, scene: &mut Scene, scale: f32) {
        let has_tracks = !self.motions.baked.is_empty() || !self.motions.glides.is_empty();
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if index == 0 {
                continue;
            }
            self.separate_what_closes(scene, index);
            let viewport = self.resolve_pane(index, scale, true);
            self.note_scale(index);
            let pane = &self.panes[index];
            let corner = self.panes.corner(index);
            let scroll_view = self.scroll_view_around(index);
            let stretched = pane.stretched_layers().into_iter().flatten();
            for layer in pane.layers.iter().chain(stretched) {
                scene.set_scroll_view(layer, scroll_view);
            }
            if has_tracks {
                self.motions.may_retry |= self.place_beside_tracks(scene, pane, corner);
            } else {
                let place = pane.placement(corner);
                (pane.layers.iter()).for_each(|layer| scene[layer].place(place));
                for (layer, place) in pane.stretched_placements(corner).into_iter().flatten() {
                    scene[layer].place(place);
                }
            }
            if let (Some(thumb), Some(viewport)) = (&pane.indicator, viewport) {
                thumb.place(scene, pane, viewport, scale);
            }
        }
    }

    // One whose content all fits takes nothing along.
    fn scroll_view_around(&self, mut pane: usize) -> Option<ScrollView> {
        while pane != 0 {
            let current = &self.panes[pane];
            let scrolls = current.node.is_some() && !current.only_clips && current.extent > 0.0;
            if let Some(base) = current.layers.first.filter(|_| scrolls) {
                return Some(ScrollView {
                    base,
                    is_sideways: current.axis == Axis::Horizontal,
                });
            }
            pane = current.parent;
        }
        None
    }

    fn place_beside_tracks(&self, scene: &mut Scene, pane: &Pane, corner: [f32; 2]) -> bool {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(pane.parent), outward);
        let outer = around.find_map(|pane| self.panes[pane].layers.first);
        let mut has_strayed = outer.is_some_and(|layer| scene[layer].track().is_some());
        for (layer, place) in pane.layer_placements(corner) {
            let there = &mut scene[layer];
            if there.track().is_some() {
                has_strayed = there.placement() != place;
                if !has_strayed {
                    continue;
                }
            }
            there.place(place);
        }
        has_strayed
    }

    pub(super) fn resolve_pane(&mut self, index: usize, scale: f32, at_rest: bool) -> Option<Rect> {
        if let Some(node) = self.panes[index].node {
            return Some(self.resolve_scroller(index, node, scale, at_rest));
        }
        self.resolve_moved(index, scale, at_rest);
        let pane = &self.panes[index];
        if pane.flight.is_some() || pane.stretch.is_some() {
            let grown = self.fly(index, scale, at_rest);
            self.resolve_stretch(index, grown, scale, at_rest);
        }
        None
    }

    fn resolve_moved(&mut self, index: usize, scale: f32, at_rest: bool) {
        let pane = &self.panes[index];
        let frame = pane.carried.map(|node| self.nodes.frames[node]);
        let stuck = pane.stick.and_then(|stick| self.sticky_offset(stick));
        let outer = &self.panes[pane.parent];
        let (shift, clip, transform) = (outer.origin, outer.clip, outer.transform);
        let opacity = outer.total_opacity;

        let pane = &mut self.panes[index];
        pane.total_opacity = opacity * pane.shown_opacity();
        pane.clip = clip;
        let turned = pane.transform_values.zip(frame);
        let [wide, tall] = turned.map_or([0.0, 0.0], |(turn, frame)| {
            [turn.slide[0] * frame.w, turn.slide[1] * frame.h]
        });
        let [x, y] = pane.shift();
        let by = [x + wide, y + tall];
        pane.widen_stride([by[0], by[1] + stuck.map_or(0.0, |(stuck, ..)| stuck)]);
        let edge = |value: f64| to_edge(value, scale, at_rest);
        let [across, down] = by.map(|by| edge(f64::from(by)));
        pane.origin = match stuck {
            Some((_, from, away)) => [shift[0] + across, from + edge(f64::from(by[1]) + away)],
            None => [shift[0] + across, shift[1] + down],
        };
        pane.transform = match turned {
            Some((turn, frame)) => {
                let pivot = [
                    frame.x + frame.w / 2.0 + pane.origin[0],
                    frame.y + frame.h / 2.0 + pane.origin[1],
                ];
                Transform::around(pivot, turn.scale, turn.radians).then(&transform)
            }
            None => transform,
        };
    }

    fn resolve_scroller(&mut self, index: usize, node: usize, scale: f32, at_rest: bool) -> Rect {
        let outer = &self.panes[self.panes[index].parent];
        let (shift, clip, transform) = (outer.origin, outer.clip, outer.transform);
        let opacity = outer.total_opacity;
        let before = self.panes[index].scrolled.min(self.panes[index].extent);
        self.refresh_extent(index);
        let past = before - self.panes[index].extent;
        if past > 0.0 {
            self.start_lag(index, past);
        }
        self.follow_end(index, node);
        let frame = self.stretched_box(node, scale);
        let shown = frame.at(frame.x + shift[0], frame.y + shift[1]);
        let own = self.clip_of(node, shown, &transform);

        let pane = &mut self.panes[index];
        pane.total_opacity = opacity * pane.shown_opacity();
        pane.scrolled = pane.scrolled.clamp(0.0, pane.extent);
        if let Some(elastic) = &mut pane.elastic {
            let by = elastic.offset();
            if (by < 0.0 && pane.scrolled > 0.0)
                || (by > 0.0 && pane.scrolled < pane.extent)
                || (by != 0.0 && pane.extent == 0.0)
            {
                elastic.reset();
            }
        }
        let scrolled = pane.scrolled - pane.base + pane.overscroll();
        let distance = to_edge(scrolled, scale, at_rest);
        pane.origin = match pane.axis {
            Axis::Horizontal => [shift[0] - distance, shift[1]],
            Axis::Vertical => [shift[0], shift[1] - distance],
        };
        pane.clip = Some(clip.map_or(own, |outer| own.within(&outer)));
        pane.transform = transform;
        shown
    }

    pub(super) fn refresh_extent(&mut self, index: usize) {
        if let Some(node) = self.panes[index].node
            && std::mem::take(&mut self.panes[index].needs_extent)
            && !self.panes[index].only_clips
        {
            self.panes[index].extent = self.extent_now(index, node);
        }
    }

    pub(super) fn extent_now(&self, pane: usize, node: usize) -> f64 {
        let measured = self.measured_extent(pane, node);
        measured.unwrap_or_else(|| self.extent(node, self.panes[pane].axis))
    }

    pub(super) fn to_window_rect(&self, pane: usize, rect: Rect) -> Rect {
        let pane = &self.panes[pane];
        let [x, y] = pane.origin;
        pane.transform.bounds(rect.at(rect.x + x, rect.y + y))
    }

    pub(super) fn window_frame(&self, target: NodeRef) -> Option<Rect> {
        if !self.is_there(target) {
            return None;
        }
        let pane = self.pane_of(target.node);
        Some(self.to_window_rect(pane, self.nodes.frames[target.node]))
    }

    pub(super) fn to_content(&self, pane: usize, point: [f32; 2]) -> Option<[f32; 2]> {
        let pane = &self.panes[pane];
        let [x, y] = pane.transform.invert(point)?;
        Some([x - pane.origin[0], y - pane.origin[1]])
    }

    pub(super) fn to_pane(&self, pane: usize, point: [f32; 2]) -> [f32; 2] {
        self.panes[pane].transform.invert(point).unwrap_or(point)
    }

    // Content that all fits has nowhere to go, but may still be pulled, or take the keyboard along.
    pub(super) fn takes_drags(&self, index: usize) -> bool {
        let pane = &self.panes[index];
        let takes_keyboard = self.keyboard_dismiss(index) != KeyboardDismiss::Never;
        !pane.is_locked && (pane.extent > 0.0 || pane.pull.is_some() || takes_keyboard)
    }

    pub(super) fn scrollable_along(&self, mut pane: usize, axis: Axis) -> Option<usize> {
        while pane != 0 {
            let current = &self.panes[pane];
            if current.axis == axis && self.takes_drags(pane) {
                return Some(pane);
            }
            pane = current.parent;
        }
        None
    }
}

pub(super) fn to_edge(value: f64, scale: f32, at_rest: bool) -> f32 {
    if at_rest {
        ((value * f64::from(scale)).round() / f64::from(scale)) as f32
    } else {
        value as f32
    }
}

pub(crate) fn window_frame(target: NodeRef) -> Option<Rect> {
    with(|host| host.window_frame(target))
}
