//! The position of the panes in the window, and conversions between their coordinates.

use aratu_layout::Axis;
use aratu_scene::{Placement, Rect, Scene, ScrollView, Transform};

use super::indicator::place_thumb;
use super::nodes::NodeRef;
use super::panes::Pane;
use super::panes::marks::Marks;
use super::way::BOTH_AXES;
use super::{Host, keeping_rest};
use crate::clock;
use crate::element::lists::KeyboardDismiss;

#[cfg(test)]
thread_local! {
    pub(super) static PLACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn map_about([left, top]: [f32; 2], [a, b, c, d, x, y]: [f32; 6]) -> Transform {
    Transform {
        matrix: [a, b, c, d],
        translate: [left + x - a * left - c * top, top + y - b * left - d * top],
    }
}

impl Pane {
    fn seen_from_inside(&self) -> (Placement, [bool; 2]) {
        (self.place, self.scrolls())
    }

    fn may_move_only_what_is_inside(&self) -> bool {
        let has_sticky_rows = self
            .rows
            .as_ref()
            .is_some_and(|rows| rows.headers.is_some());
        has_sticky_rows || self.mask.is_some() || self.stretch.is_some()
    }
}

impl Host {
    pub(super) fn apply_panes(&mut self, scene: &mut Scene, scale: f32) {
        if !self.shared.is_empty() {
            self.place_flights_again();
        }
        if !self.shared.is_empty() || self.fields.focused.is_some() {
            self.place_needed_while_hidden();
        }
        self.panes.marks.begin();
        let has_tracks = !self.motions.baked.is_empty() || !self.motions.glides.is_empty();
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if index == 0 {
                continue;
            }
            let (goes_along, marks) = (self.panes.goes_along(index), self.panes.marks.now(index));
            let is_due = marks.has(Marks::ASKED) || goes_along && !self.stays_hidden(index);
            if !is_due {
                continue;
            }
            let pane = &self.panes[index];
            let may_stay = pane.holds_panes && !goes_along && !marks.has(Marks::MOVED);
            let before = may_stay.then(|| pane.seen_from_inside());
            self.place_pane(scene, index, scale, has_tracks);
            let pane = &self.panes[index];
            let stays = before.is_some_and(|before| {
                pane.seen_from_inside() == before && !pane.may_move_only_what_is_inside()
            });
            if pane.holds_panes && !stays {
                self.panes.marks.mark_now(index, Marks::MOVED);
            }
        }
    }

    fn place_pane(&mut self, scene: &mut Scene, index: usize, scale: f32, has_tracks: bool) {
        #[cfg(test)]
        PLACED.set(PLACED.get() + 1);
        self.separate_what_closes(scene, index);
        let viewport = self.resolve_pane(index, scale, true);
        self.note_scale(index);
        let pane = &self.panes[index];
        let corner = self.panes.corner(index);
        let scroll_view = self.scroll_view_around(index);
        let place = pane.placement(corner);
        for layer in pane.layers.iter() {
            scene.set_scroll_view(layer, scroll_view);
        }
        if has_tracks {
            self.motions.may_retry |= self.place_beside_tracks(scene, pane, corner);
        } else {
            (pane.layers.iter()).for_each(|layer| scene[layer].place(place));
        }
        if pane.stretch.is_some() {
            for (layer, place) in pane.stretched_placements(corner).into_iter().flatten() {
                scene.set_scroll_view(layer, scroll_view);
                if !has_tracks {
                    scene[layer].place(place);
                }
            }
        }
        if let Some(viewport) = viewport {
            let with_thumb = pane.ways().filter(|way| way.indicator.is_some());
            with_thumb.for_each(|way| {
                let view = (viewport, self.is_pane_mirrored(index));
                place_thumb(scene, (pane, way), view, scale);
            });
        }
        self.panes[index].is_put_away = place.opacity == 0.0 && !has_tracks;
    }

    // One whose content all fits takes nothing along.
    fn scroll_view_around(&self, mut pane: usize) -> Option<ScrollView> {
        while pane != 0 {
            let current = &self.panes[pane];
            let scrolls = current.scrolls();
            if let Some(base) = current.layers.first.filter(|_| scrolls != [false; 2]) {
                return Some(ScrollView { base, scrolls });
            }
            pane = current.parent;
        }
        None
    }

    fn place_beside_tracks(&self, scene: &mut Scene, pane: &Pane, corner: [f32; 2]) -> bool {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(pane.parent), outward);
        let outer = around.find_map(|pane| self.panes[pane].layers.first);
        let mut has_strayed =
            outer.is_some_and(|layer| scene[layer].track_by(clock::now).is_some());
        for (layer, place) in pane.layer_placements(corner) {
            let there = &mut scene[layer];
            if there.track_by(clock::now).is_some() {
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
        let is_mirrored = self.is_pane_mirrored(index);
        let pane = &self.panes[index];
        let frame = pane.carried.map(|node| self.nodes.frames[node]);
        let stuck = pane.stick.and_then(|stick| self.sticky_offset(stick));
        let outer = self.panes[pane.parent].place;
        let opacity = self.opacity_around(index);
        let corner = pane.map.is_some().then(|| self.panes.corner(index));

        let pane = &mut self.panes[index];
        pane.place.opacity = opacity * pane.shown_opacity();
        pane.place.clip = outer.clip;
        let (mut turned, mut by) = (pane.transform_values.zip(frame), pane.moved_by(frame));
        if is_mirrored {
            by[0] = -by[0];
            turned = turned.map(|(turn, frame)| (turn.mirrored(), frame));
        }
        let stray = [by[0], by[1] + stuck.map_or(0.0, |(stuck, ..)| stuck)];
        let mut goes_farther = match turned {
            Some((turn, frame)) => pane.follow_turn(turn, frame, stray),
            None => pane.widen_stride(stray),
        };
        let edge = |value: f64| to_edge(value, scale, at_rest);
        let [across, down] = by.map(|by| edge(f64::from(by)));
        let [left, top] = outer.offset;
        pane.place.offset = match stuck {
            Some((_, from, away)) => [left + across, from + edge(f64::from(by[1]) + away)],
            None => [left + across, top + down],
        };
        pane.place.transform = match turned {
            Some((turn, frame)) => {
                let [x, y] = pane.place.offset;
                let pivot = [frame.x + frame.w / 2.0 + x, frame.y + frame.h / 2.0 + y];
                Transform::around_axes(pivot, turn.scale, turn.radians).then(&outer.transform)
            }
            None => outer.transform,
        };
        if let Some((map, (corner, frame))) = pane.map.as_deref().zip(corner.zip(frame)) {
            let ([x, y], map) = (pane.place.offset, *map);
            let there = map_about([corner[0] + x, corner[1] + y], map);
            pane.place.transform = there.then(&pane.place.transform);
            goes_farther |= pane.follow_map(map_about(corner, map), frame);
        }
        if let Some(frame) = frame.filter(|_| pane.clip_radius > 0.0) {
            pane.clip_to(frame, pane.clip_radius);
        }
        if let Some(frame) = frame.filter(|_| pane.mask.is_some()) {
            pane.cut_along(frame);
        }
        if goes_farther {
            self.forget_spreads_around(index);
        }
    }

    fn resolve_scroller(&mut self, index: usize, node: usize, scale: f32, at_rest: bool) -> Rect {
        let outer = self.panes[self.panes[index].parent].place;
        let way = &self.panes[index].way;
        let before = way.scrolled.min(way.travel.most);
        self.refresh_travel(index);
        let past = before - self.panes[index].way.travel.most;
        if past > 0.0 {
            self.start_lag(index, past);
        }
        if !self.hold_row(index, node) {
            self.follow_end(index, node);
        }
        let frame = self.stretched_box(node, scale);
        let [x, y] = outer.offset;
        let shown = frame.at(frame.x + x, frame.y + y);
        let own = self.clip_of(node, shown, &outer.transform);

        let pane = &mut self.panes[index];
        pane.keep_within_ends();
        let gone = pane.shift_of_content();
        let [across, down] = gone.map(|by| to_edge(by, scale, at_rest));
        pane.place = Placement {
            offset: [x - across, y - down],
            opacity: outer.opacity * pane.shown_opacity(),
            clip: Some(outer.clip.map_or(own, |outer| own.within(&outer))),
            ..outer
        };
        if across != 0.0 && self.is_mirrored(node) {
            self.panes[index].place.offset[0] = x + across;
        }
        shown
    }

    pub(super) fn to_window_rect(&self, pane: usize, rect: Rect) -> Rect {
        let place = &self.panes[pane].place;
        let [x, y] = place.offset;
        place.transform.bounds(rect.at(rect.x + x, rect.y + y))
    }

    pub(super) fn window_frame(&self, target: NodeRef) -> Option<Rect> {
        if !self.is_there(target) {
            return None;
        }
        let pane = self.pane_of(target.node);
        Some(self.to_window_rect(pane, self.nodes.frames[target.node]))
    }

    pub(super) fn to_content(&self, pane: usize, point: [f32; 2]) -> Option<[f32; 2]> {
        let place = &self.panes[pane].place;
        let [x, y] = place.transform.invert(point)?;
        Some([x - place.offset[0], y - place.offset[1]])
    }

    pub(super) fn to_pane(&self, pane: usize, point: [f32; 2]) -> [f32; 2] {
        let place = &self.panes[pane].place;
        place.transform.invert(point).unwrap_or(point)
    }

    // Content that all fits has nowhere to go, but may still be pulled, or take the keyboard along.
    pub(super) fn takes_drags_along(&self, index: usize, axis: Axis) -> bool {
        let pane = &self.panes[index];
        let Some(way) = pane.way_along(axis).filter(|_| !pane.is_locked) else {
            return false;
        };
        let is_first = axis == pane.way.axis;
        let takes_more = || {
            let takes_keyboard = self.keyboard_dismiss(index) != KeyboardDismiss::Never;
            pane.pull.is_some() || takes_keyboard
        };
        way.travel.is_any() || is_first && takes_more()
    }

    pub(super) fn takes_drags(&self, index: usize) -> bool {
        let mut axes = BOTH_AXES.into_iter();
        axes.any(|axis| self.takes_drags_along(index, axis))
    }

    pub(super) fn scrollable_along(&self, mut pane: usize, axis: Axis) -> Option<usize> {
        while pane != 0 {
            if self.takes_drags_along(pane, axis) {
                return Some(pane);
            }
            pane = self.panes[pane].parent;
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
    keeping_rest(|host| {
        host.place_hidden(target);
        let frame = host.window_frame(target)?;
        Some(host.frame_for_app(frame))
    })
}
