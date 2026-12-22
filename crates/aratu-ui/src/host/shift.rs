//! Elements that spring to the place layout gives them, from the one they had.

use aratu_reactive::Signal;
use aratu_scene::Rect;

use super::{Host, intersection};
use crate::Spring;
use crate::element::Shift;

/// Where layout last put an element in what it is in, and what it springs from there with.
pub(super) struct Shifting {
    shift: Shift,
    place: Option<[f32; 2]>,
}

/// A signal to put aside by some distance, and to have spring back.
pub(crate) type Aside = (Signal<f32>, f32, Spring);

impl Host {
    pub(super) fn add_shift(&mut self, node: usize, shift: Shift) {
        self.shifts.insert(node, Shifting { shift, place: None });
    }

    /// Notes how far layout took an element, `place` in what it is in, unless nobody sees it go.
    pub(super) fn follow_place(&mut self, node: usize, place: [f32; 2], frame: Rect) {
        let Some(shifting) = self.shifts.get_mut(&node) else {
            return;
        };
        let shift = shifting.shift;
        let Some(before) = shifting.place.replace(place).filter(|_| !self.still) else {
            return;
        };
        let moved = [place[0] - before[0], place[1] - before[1]];
        if moved == [0.0, 0.0] || self.shows_another_row(node) {
            return;
        }
        let was = self.frames[node];
        let [x, y] = shift.aside.map(|aside| aside.get_untracked());
        let was = was.at(frame.x - moved[0] + x, frame.y - moved[1] + y);
        if self.is_in_sight(node, was) || self.is_in_sight(node, frame) {
            let moved = shift.aside.into_iter().zip(moved);
            let moved = moved.filter(|(_, by)| *by != 0.0);
            self.shifted
                .extend(moved.map(|(aside, by)| (aside, -by, shift.model)));
        }
    }

    /// Whether an element is in a row of a list that shows another index since the last layout.
    fn shows_another_row(&self, node: usize) -> bool {
        let outward = |node: &usize| self.tree.parent(*node);
        !self.renewed.is_empty()
            && std::iter::successors(Some(node), outward).any(|node| self.renewed.contains(&node))
    }

    /// Whether any of a box, laid out next to an element that moves by itself, shows now.
    pub(super) fn is_in_sight(&self, node: usize, frame: Rect) -> bool {
        let Some(own) = self.moved_of[node] else {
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
