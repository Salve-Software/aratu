//! `animate_layout`: springs an element from its old position and size to the new ones.

use aratu_layout::Axis;
use aratu_reactive::{Scope, Signal};
use aratu_scene::{Rect, Scene};

use super::Host;
use super::flush::intersection;
use super::mirror::turned;
use super::nodes::NodeRef;
use crate::Spring;
use crate::element::motion::{LayoutShift, MotionSpec};

pub(super) struct AnimatedLayout {
    shift: LayoutShift,
    spring: Spring,
    place: Option<[f32; 2]>,
    scope: Scope,
}

impl AnimatedLayout {
    pub(super) fn model(&self) -> Spring {
        self.spring
    }

    pub(super) fn current_offset(&self, axis: Axis) -> f32 {
        self.shift.offset[axis as usize].get_untracked()
    }

    pub(super) fn start_from(&self, axis: Axis, by: f32) -> SpringStart {
        (self.shift.offset[axis as usize], by, self.spring)
    }
}

pub(crate) type SpringStart = (Signal<f32>, f32, Spring);

impl Host {
    // One that is going on goes on, with the new spring.
    pub(super) fn animate_layout_of(&mut self, node: usize, motion: &mut MotionSpec) {
        let Some(spring) = motion.layout_animation.take() else {
            return self.end_layout_animation(node);
        };
        if let Some(animated) = self.exits.layout_animations.get_mut(&node) {
            animated.spring = spring;
            motion.layout_shift = Some(animated.shift);
            return;
        }
        let scope = self.new_scope();
        let shift = scope.run(LayoutShift::none);
        motion.layout_shift = Some(shift);
        let animated = AnimatedLayout {
            shift,
            spring,
            place: None,
            scope,
        };
        self.exits.layout_animations.insert(node, animated);
    }

    pub(super) fn end_layout_animation(&mut self, node: usize) {
        if let Some(animated) = self.exits.layout_animations.remove(&node) {
            self.end_scope(animated.scope);
        }
    }

    pub(super) fn layout_shifts(&self, of: NodeRef) -> Option<[Signal<f32>; 4]> {
        let animated = self.exits.layout_animations.get(&of.node);
        let animated = animated.filter(|_| self.is_alive(of))?;
        Some(animated.shift.signals())
    }

    pub(super) fn reset_layout_animation(&mut self, node: usize) {
        if let Some(shifting) = self.exits.layout_animations.get_mut(&node) {
            shifting.place = None;
        }
    }

    pub(super) fn animate_from_last(
        &mut self,
        scene: &mut Scene,
        node: usize,
        place: [f32; 2],
        frame: Rect,
    ) {
        let Some(shifting) = self.exits.layout_animations.get_mut(&node) else {
            return;
        };
        let (shift, spring) = (shifting.shift, shifting.spring);
        let place_now = (frame.w.max(frame.h) > 0.0).then_some(place);
        let before = std::mem::replace(&mut shifting.place, place_now);
        let Some((before, _)) = before.zip(place_now).filter(|_| !self.exits.still) else {
            return;
        };
        let was = self.nodes.frames[node];
        let moved = [place[0] - before[0], place[1] - before[1]];
        let grown = if self.has_box(node) {
            [frame.w - was.w, frame.h - was.h]
        } else {
            [0.0, 0.0]
        };
        if [moved, grown] == [[0.0; 2]; 2] || self.shows_another_row(node) {
            return;
        }
        let moved = if self.starts_at_right(node) == self.is_mirrored(node) {
            moved
        } else {
            turned(moved)
        };
        let [x, y] = shift.offset.map(Signal::get_untracked);
        let [across, down] = self.turned_in(node, [x - moved[0], y - moved[1]]);
        let was = was.at(frame.x + across, frame.y + down);
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            self.note_spring(node, spring);
            if grown != [0.0; 2] {
                self.separate_box(scene, node);
            }
            let ways = shift.offset.into_iter().zip(moved);
            let ways = ways.chain(shift.stretch.into_iter().zip(grown));
            let ways = ways.filter(|(_, by)| *by != 0.0);
            self.exits
                .moved
                .extend(ways.map(|(aside, by)| (aside, -by, spring)));
        }
    }

    fn shows_another_row(&self, node: usize) -> bool {
        let mut around = self.ancestors(Some(node));
        !self.lists.renewed.is_empty() && around.any(|node| self.lists.renewed.contains(&node))
    }

    pub(super) fn is_in_sight(&self, node: usize, frame: Rect) -> bool {
        let Some(own) = self.panes.moved.get(node) else {
            return false;
        };
        let around = &self.panes[self.panes[own].parent];
        let [x, y] = around.place.offset;
        let shown = around
            .place
            .transform
            .bounds(frame.at(frame.x + x, frame.y + y));
        let (width, height, _) = self.view;
        let window = Rect::new(0.0, 0.0, width, height);
        let seen = intersection(shown, around.place.clip_rect().unwrap_or(window));
        seen.w > 0.0 && seen.h > 0.0
    }
}
