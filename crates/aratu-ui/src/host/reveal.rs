//! Scrolls to make the caret, what is around its field, or an element visible.

use std::iter;

use aratu_layout::Axis;
use aratu_scene::Rect;
use rustc_hash::FxHashSet;

use super::Host;
use super::environment::{bottom_bar, current_letters};
use super::mirror::mirrored_in;
use super::nodes::NodeRef;
use super::travel::start_and_length;
use super::way::Way;

const REVEAL_MARGIN: [f32; 2] = [0.0, 8.0];
const ROOM_OF_A_LABEL: f32 = 44.0;
const ROOM_OF_A_NEW_ERROR: f32 = 88.0;
const FOUR_LINES: f32 = 120.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reveal {
    #[default]
    Nothing,
    Caret,
    Field,
    FieldOverRisingKeyboard,
}

fn ends_of(part: Rect) -> [f32; 2] {
    [part.y, part.y + part.h]
}

impl Way {
    // Between the insets of the content, and over what covers the view from a height on.
    fn open_part(&self, view: Rect, covered: f32) -> [f32; 2] {
        let [start, room] = start_and_length(self.axis, view);
        let [before, after] = self.content_insets;
        let end = start + room - after;
        match self.axis {
            Axis::Horizontal => [start + before, end],
            Axis::Vertical => [start + before, end.min(covered)],
        }
    }

    pub(super) fn place_that_shows(
        &self,
        part: Rect,
        view: Rect,
        covered: f32,
        keeps_margin: bool,
    ) -> f64 {
        let [from, length] = start_and_length(self.axis, part);
        let [start, end] = self.open_part(view, covered);
        let end = match self.axis {
            Axis::Horizontal => end,
            Axis::Vertical => end.max(start + length),
        };
        let from = f64::from(from) + self.base;
        let margin = REVEAL_MARGIN[self.axis as usize];
        let kept = if keeps_margin { margin } else { 0.0 };
        let in_sight = from + f64::from(length + kept - end)..=from - f64::from(start);
        if in_sight.contains(&self.scrolled) {
            return self.travel.clamp(self.scrolled);
        }
        let margin = margin.min((end - start - length) / 2.0).max(0.0);
        let least = from + f64::from(length + margin - end);
        let most = from - f64::from(start + margin);
        let scrolled = self.scrolled.max(least).min(most.max(least));
        self.travel.clamp(scrolled)
    }

    fn reveal(&mut self, part: Rect, view: Rect, covered: f32, keeps_margin: bool) -> bool {
        let scrolled = self.place_that_shows(part, view, covered, keeps_margin);
        if scrolled == self.scrolled {
            return false;
        }
        self.scrolled = scrolled;
        self.momentum.stop();
        true
    }
}

impl Host {
    pub(super) fn reveal_writing(&mut self) {
        if self.fields.focused.is_none() && self.fields.revealing == Reveal::Nothing {
            return;
        }
        let wanted = std::mem::take(&mut self.fields.revealing);
        let is_rising = wanted == Reveal::FieldOverRisingKeyboard;
        if self.fields.focused.is_none() {
            return self.reveal_native_field(is_rising);
        }
        let has_grown = |(around, height): (NodeRef, f32)| {
            self.is_alive(around) && self.nodes.frames[around.node].h > height
        };
        let around = self
            .fields
            .revealed
            .filter(|_| self.fields.focused.is_some());
        let is_joined = around.is_some_and(has_grown);
        let wanted = if is_joined { Reveal::Field } else { wanted };
        if wanted == Reveal::Nothing {
            return;
        }
        if let Some((layer, caret)) = self.caret_rect() {
            let pane = self.panes.of_layer.get(layer).unwrap_or(0);
            self.reveal_rect(pane, caret);
        }
        if wanted >= Reveal::Field {
            let near = if is_joined {
                ROOM_OF_A_NEW_ERROR
            } else {
                ROOM_OF_A_LABEL
            };
            let around = self.around_writing(near * current_letters().scale);
            let kept = around.map(|(node, _)| (self.node_ref(node), self.nodes.frames[node].h));
            self.fields.revealed = kept;
            if let Some((node, part)) = around {
                self.reveal_over_keyboard(self.pane_of(node), part, is_rising);
            }
        }
    }

    fn reveal_native_field(&mut self, is_rising: bool) {
        let is_shown = self.fields.keyboard_height > bottom_bar();
        let Some((node, field)) = self.native_field().filter(|_| is_shown) else {
            return;
        };
        let room = self.room_around(node).map_or(field.h, |(_, room)| room);
        let shown = Rect::new(field.x, field.y, field.w, field.h.min(room));
        self.reveal_over_keyboard(self.pane_of(node), shown, is_rising);
    }

    // The line that is written in, with the end of its field, its label and its error if they are near.
    fn around_writing(&self, near: f32) -> Option<(usize, Rect)> {
        let field = self.editing_field()?;
        let (scroller, room) = self.room_around(field)?;
        let own = self.nodes.frames[field];
        let line = self.line_of_a_long_text(field).unwrap_or(own);
        let [first, last] = ends_of(line);
        let mut ends = [first, last];
        let mut whole = field;
        for node in iter::once(field).chain(self.around_no_other(field, scroller)) {
            let [above, below] = ends_of(self.nodes.frames[node]);
            let is_near = [first - above <= near, below - last <= near];
            if is_near[0] {
                ends[0] = ends[0].min(above);
            }
            if is_near[1] {
                ends[1] = ends[1].max(below);
            }
            if is_near == [true; 2] {
                whole = node;
            }
        }
        let fits = |ends: &[f32; 2]| ends[1] - ends[0] <= room;
        let ends = [ends, ends_of(own)].into_iter().find(fits);
        let [top, bottom] = ends.unwrap_or([first, last]);
        Some((whole, Rect::new(own.x, top, own.w, bottom - top)))
    }

    fn room_around(&self, field: usize) -> Option<(usize, f32)> {
        let scroller = self.ancestors(Some(field)).find(|node| {
            let pane = self.panes.of_node.get(*node);
            pane.is_some_and(|pane| self.panes.scrollers.contains(&pane))
        })?;
        let pane = &self.panes[self.panes.of_node.get(scroller)?];
        let (way, view) = (pane.way_along(Axis::Vertical)?, self.nodes.frames[scroller]);
        let [start, end] = way.open_part(view, self.keyboard_top_in(pane.parent));
        let margins = 2.0 * REVEAL_MARGIN[Axis::Vertical as usize];
        Some((scroller, end - start - margins))
    }

    fn around_no_other(&self, field: usize, scroller: usize) -> impl Iterator<Item = usize> {
        let others = self.fields.by_node.iter();
        let others = others.filter(|(node, other)| **node != field && other.is_editable());
        let of_others: FxHashSet<usize> = others
            .flat_map(|(node, _)| self.ancestors(Some(*node)))
            .collect();
        let pane = self.pane_of(field);
        let around = self.ancestors(self.nodes.tree.parent(field));
        around.take_while(move |node| {
            *node != scroller && !of_others.contains(node) && self.pane_of(*node) == pane
        })
    }

    fn line_of_a_long_text(&self, field: usize) -> Option<Rect> {
        let grows = self.fields[field].inside.is_none();
        let is_long = self.nodes.frames[field].h > FOUR_LINES * current_letters().scale;
        let caret = self.caret_rect().filter(|_| grows && is_long);
        caret.map(|(_, line)| line)
    }

    pub(super) fn keyboard_top_in(&self, pane: usize) -> f32 {
        self.view.1 - self.fields.keyboard_height - self.panes[pane].place.offset[1]
    }

    pub(super) fn reveal_rect(&mut self, pane: usize, part: Rect) {
        self.reveal_over_keyboard(pane, part, false);
    }

    fn reveal_over_keyboard(&mut self, pane: usize, mut part_shown: Rect, keeps_margin: bool) {
        let mut index = pane;
        while index != 0 {
            self.refresh_travel(index);
            let outer = self.panes[index].parent;
            let covered = self.keyboard_top_in(outer);
            let is_mirrored = self.is_pane_mirrored(index);
            let mut has_moved = false;
            let pane = &mut self.panes[index];
            if let Some(node) = pane.node {
                let view = self.nodes.frames[node];
                let seen = |part: Rect| {
                    if is_mirrored {
                        mirrored_in(view, part)
                    } else {
                        part
                    }
                };
                part_shown = seen(part_shown);
                for way in pane.ways_mut() {
                    has_moved |= way.reveal(part_shown, view, covered, keeps_margin);
                    let gone = (way.scrolled - way.base) as f32;
                    match way.axis {
                        Axis::Horizontal => part_shown.x -= gone,
                        Axis::Vertical => part_shown.y -= gone,
                    }
                }
                part_shown = seen(part_shown);
            } else {
                let [across, down] = pane.offset;
                part_shown.x += if is_mirrored { -across } else { across };
                part_shown.y += down;
            }
            self.place_again_if(index, has_moved);
            index = outer;
        }
    }
}
