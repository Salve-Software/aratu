//! Where the panes are, and what is under a point of the window.

use aratu_scene::{LayerId, Rect, Scene, Transform};

use super::Host;
use super::placing::intersection;
use crate::element::Axis;

impl Axis {
    pub(super) fn dominant(x: f32, y: f32) -> Self {
        if x.abs() > y.abs() {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }

    pub(super) fn component(self, x: f32, y: f32) -> f32 {
        match self {
            Self::Horizontal => x,
            Self::Vertical => y,
        }
    }
}

impl Host {
    fn extent(&self, node: usize, axis: Axis) -> f64 {
        let end = |child| {
            let [x, y, width, height] = self.nodes.tree.place(child);
            axis.component(x + width, y + height)
        };
        let end = self.nodes.tree.children(node).map(end).fold(0.0, f32::max);
        let [_, _, width, height] = self.nodes.tree.place(node);
        let [_, _, right, bottom] = self.nodes.tree.style(node).padding;
        let (padding, size) = (axis.component(right, bottom), axis.component(width, height));
        f64::from((end + padding - size).max(0.0))
    }

    /// Gives every pane's layers their offset, their clip, their fade and their transform.
    pub(super) fn place_panes(&mut self, scene: &mut Scene, scale: f32) {
        let told = !self.motions.baked.is_empty() || !self.motions.glides.is_empty();
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if index == 0 {
                continue;
            }
            let viewport = self.settle_pane(index, scale, true);
            self.note_growth(index);
            let pane = &self.panes[index];
            let on_track = |layer: LayerId| scene[layer].track().is_some();
            let outer = self.panes[pane.parent].layers.first;
            let mut strayed = told && outer.is_some_and(on_track);
            for (layer, place) in pane.placed() {
                let there = &mut scene[layer];
                if told && there.track().is_some() {
                    strayed = there.placement() != place;
                    if !strayed {
                        continue;
                    }
                }
                there.place(place);
            }
            self.motions.strayed |= strayed;
            if let (Some(thumb), Some(viewport)) = (&pane.indicator, viewport) {
                thumb.place(scene, pane, viewport, scale);
            }
        }
    }

    /// Works out where a pane is, on whole pixels when `at_rest`; for a scroll element, returns its box.
    pub(super) fn settle_pane(&mut self, index: usize, scale: f32, at_rest: bool) -> Option<Rect> {
        let edge = |value: f64| match at_rest {
            true => ((value * f64::from(scale)).round() / f64::from(scale)) as f32,
            false => value as f32,
        };
        let outer = &self.panes[self.panes[index].parent];
        let (shift, outer_clip, outer_fade) = (outer.shift, outer.clip, outer.fade);
        let outer_transform = outer.transform;
        self.panes[index].fade = outer_fade * self.panes[index].opacity;
        let Some(node) = self.panes[index].node else {
            let turned = self.panes[index]
                .turn
                .map(|turn| (turn, self.nodes.frames[turn.node]));
            let stuck = self.panes[index].stick.and_then(|stick| self.stuck(stick));
            let pane = &mut self.panes[index];
            let [wide, tall] = turned.map_or([0.0, 0.0], |(turn, frame)| {
                [turn.slide[0] * frame.w, turn.slide[1] * frame.h]
            });
            let by = [pane.offset[0] + wide, pane.offset[1] + tall];
            pane.stray([by[0], by[1] + stuck.map_or(0.0, |(stuck, ..)| stuck)]);
            let [across, down] = by.map(|by| edge(f64::from(by)));
            pane.shift = match stuck {
                Some((_, from, away)) => [shift[0] + across, from + edge(f64::from(by[1]) + away)],
                None => [shift[0] + across, shift[1] + down],
            };
            pane.clip = outer_clip;
            pane.transform = match turned {
                Some((turn, frame)) => {
                    let pivot = [
                        frame.x + frame.w / 2.0 + pane.shift[0],
                        frame.y + frame.h / 2.0 + pane.shift[1],
                    ];
                    Transform::around(pivot, turn.scale, turn.radians).then(&outer_transform)
                }
                None => outer_transform,
            };
            self.settle_stretch(index, scale, at_rest);
            return None;
        };
        let ended = self.panes[index].extent;
        self.refresh_extent(index);
        let past = self.panes[index].scrolled.min(ended) - self.panes[index].extent;
        if past > 0.0 {
            self.fall_behind(index, past);
        }
        let frame = self.stretched_box(node, scale);
        let shown = frame.at(frame.x + shift[0], frame.y + shift[1]);
        let pane = &mut self.panes[index];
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
        let distance = edge(pane.scrolled - pane.base + pane.pull());
        pane.shift = match pane.axis {
            Axis::Horizontal => [shift[0] - distance, shift[1]],
            Axis::Vertical => [shift[0], shift[1] - distance],
        };
        let seen = outer_transform.bounds(shown);
        pane.clip = Some(outer_clip.map_or(seen, |outer| intersection(seen, outer)));
        pane.transform = outer_transform;
        Some(shown)
    }

    /// Works out how far a scroll element goes again, if its content was laid out since.
    pub(super) fn refresh_extent(&mut self, index: usize) {
        if let Some(node) = self.panes[index].node
            && std::mem::take(&mut self.panes[index].stale)
        {
            self.panes[index].extent = self
                .measured_extent(index, node)
                .unwrap_or_else(|| self.extent(node, self.panes[index].axis));
        }
    }

    /// The upright box in the window around a rectangle of a pane's content.
    pub(super) fn shown_rect(&self, pane: usize, rect: Rect) -> Rect {
        let pane = &self.panes[pane];
        let [x, y] = pane.shift;
        pane.transform.bounds(rect.at(rect.x + x, rect.y + y))
    }

    /// The point of a pane's content under a point of the window.
    pub(super) fn content_at(&self, pane: usize, point: [f32; 2]) -> Option<[f32; 2]> {
        let pane = &self.panes[pane];
        let [x, y] = pane.transform.invert(point)?;
        Some([x - pane.shift[0], y - pane.shift[1]])
    }

    /// A point of the window as a pane's content sees it before it scrolls.
    pub(super) fn unturned(&self, pane: usize, point: [f32; 2]) -> [f32; 2] {
        self.panes[pane].transform.invert(point).unwrap_or(point)
    }

    /// The innermost pane under the point with somewhere to scroll to and nothing painted over it.
    pub(super) fn pane_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let scrolls = |index: &usize| {
            let pane = &self.panes[*index];
            let seen = pane.fade > 0.0 && pane.clip.is_some_and(|clip| clip.contains(x, y));
            seen && pane.extent > 0.0 && !pane.departing
        };
        let mut panes = self.panes.order.iter().rev().copied().filter(scrolls);
        let Some(hit) = scene.hit_test(x, y) else {
            return panes.next();
        };
        let node = self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied();
        let inside = |node: usize| self.panes.of_node[node].filter(scrolls);
        if let Some(pane) = self.ancestors(node).find_map(inside) {
            return Some(pane);
        }
        let height = |layer: LayerId| scene.order().iter().position(|id| *id == layer);
        let hit = height(hit.layer);
        panes.find(|pane| {
            let top = self.panes[*pane].layers.last();
            top.is_none_or(|top| height(top) > hit)
        })
    }

    pub(super) fn along(&self, mut pane: usize, axis: Axis) -> Option<usize> {
        while pane != 0 {
            let current = &self.panes[pane];
            if current.axis == axis && current.extent > 0.0 {
                return Some(pane);
            }
            pane = current.parent;
        }
        None
    }
}
