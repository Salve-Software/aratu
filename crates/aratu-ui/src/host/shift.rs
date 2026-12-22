//! Elements that spring to the place and the size layout gives them, from the ones they had.

use aratu_reactive::Signal;
use aratu_scene::{Rect, Scene};

use super::Host;
use super::placing::intersection;
use crate::Spring;
use crate::element::motion::Shift;

/// Where layout last put an element in what it is in, and what it springs from there with.
pub(super) struct Shifting {
    shift: Shift,
    place: Option<[f32; 2]>,
}

impl Shifting {
    pub(super) fn model(&self) -> Spring {
        self.shift.model
    }

    /// How far down from its place the element is now.
    pub(super) fn down(&self) -> f32 {
        self.shift.aside[1].get_untracked()
    }

    /// Has the element go to its place from so much further down.
    pub(super) fn lowered(&self, by: f32) -> Aside {
        (self.shift.aside[1], by, self.shift.model)
    }
}

/// A signal to put aside by some distance, and to have spring back.
pub(crate) type Aside = (Signal<f32>, f32, Spring);

impl Host {
    pub(super) fn add_shift(&mut self, node: usize, shift: Shift) {
        self.passing
            .shifts
            .insert(node, Shifting { shift, place: None });
    }

    /// Has an element be wherever it is put next at once.
    pub(super) fn forget_place(&mut self, node: usize) {
        if let Some(shifting) = self.passing.shifts.get_mut(&node) {
            shifting.place = None;
        }
    }

    /// Notes how far layout took an element, `place` in what it is in, and how much larger it made
    /// it, unless nobody sees it go.
    pub(super) fn follow_place(
        &mut self,
        scene: &mut Scene,
        node: usize,
        place: [f32; 2],
        frame: Rect,
    ) {
        let Some(shifting) = self.passing.shifts.get_mut(&node) else {
            return;
        };
        let shift = shifting.shift;
        let place_now = (frame.w.max(frame.h) > 0.0).then_some(place);
        let before = std::mem::replace(&mut shifting.place, place_now);
        let Some((before, _)) = before.zip(place_now).filter(|_| !self.passing.still) else {
            return;
        };
        let was = self.nodes.frames[node];
        let moved = [place[0] - before[0], place[1] - before[1]];
        let grown = match self.has_box(node) {
            true => [frame.w - was.w, frame.h - was.h],
            false => [0.0, 0.0],
        };
        if [moved, grown] == [[0.0; 2]; 2] || self.shows_another_row(node) {
            return;
        }
        let [x, y] = shift.aside.map(|aside| aside.get_untracked());
        let was = was.at(frame.x - moved[0] + x, frame.y - moved[1] + y);
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            self.note_spring(node, shift.model);
            if grown != [0.0; 2] {
                self.part_box(scene, node);
            }
            let ways = shift.aside.into_iter().zip(moved);
            let ways = ways.chain(shift.stretch.into_iter().zip(grown));
            let ways = ways.filter(|(_, by)| *by != 0.0);
            self.passing
                .shifted
                .extend(ways.map(|(aside, by)| (aside, -by, shift.model)));
        }
    }

    /// Whether an element is in a row of a list that shows another index since the last layout.
    fn shows_another_row(&self, node: usize) -> bool {
        let outward = |node: &usize| self.nodes.tree.parent(*node);
        !self.lists.renewed.is_empty()
            && std::iter::successors(Some(node), outward)
                .any(|node| self.lists.renewed.contains(&node))
    }

    /// Whether any of a box, laid out next to an element that moves by itself, shows now.
    pub(super) fn is_in_sight(&self, node: usize, frame: Rect) -> bool {
        let Some(own) = self.panes.moved[node] else {
            return false;
        };
        let around = &self.panes[self.panes[own].parent];
        let [x, y] = around.shift;
        let shown = around.transform.bounds(frame.at(frame.x + x, frame.y + y));
        let (width, height, _) = self.view;
        let window = Rect::new(0.0, 0.0, width, height);
        let seen = intersection(shown, around.clip.unwrap_or(window));
        seen.w > 0.0 && seen.h > 0.0
    }
}
