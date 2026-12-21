//! What is in the scene of the text and images inside scroll elements: only what is near sight.

use std::ops::Range;

use aratu_scene::{Rect, Scene};
use aratu_text::Ink;

use super::{Axis, Host, Label, Pane, intersection, keep};

/// Rows of a text up to which it goes in the scene whole when any of it is near sight.
const SHORT: usize = 32;
/// The least a pane is taken to move by, in points; each time it goes further, twice as much.
const STRIDE: f32 = 64.0;
/// How much further than what shows the content of a scroll element is lit, in lengths of its box.
const MARGIN: f32 = 0.5;
/// Things a pane lists before it looks for ones that are gone among them.
const CROWD: usize = 64;

#[cfg(test)]
thread_local! {
    pub(super) static CULLING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether what is out of sight stays out of the scene; tests compare with a scene that has it.
pub(super) fn may_cull() -> bool {
    #[cfg(test)]
    return CULLING.get();
    #[cfg(not(test))]
    true
}

/// A text, by its label, or an image, by its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Thing {
    Text(usize),
    Image(usize),
}

fn is_empty(rect: Rect) -> bool {
    rect.w <= 0.0 || rect.h <= 0.0
}

fn overlap(a: Rect, b: Rect) -> bool {
    let across = a.x < b.x + b.w && b.x < a.x + a.w;
    across && a.y < b.y + b.h && b.y < a.y + a.h && !is_empty(a) && !is_empty(b)
}

fn covers(outer: Rect, inner: Rect) -> bool {
    let from = outer.x <= inner.x && outer.y <= inner.y;
    from && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h
}

/// A rectangle that reaches further along an axis, back and on.
fn stretched(rect: Rect, axis: Axis, back: f32, on: f32) -> Rect {
    match axis {
        Axis::Horizontal => Rect::new(rect.x - back, rect.y, rect.w + back + on, rect.h),
        Axis::Vertical => Rect::new(rect.x, rect.y - back, rect.w, rect.h + back + on),
    }
}

impl Pane {
    /// Has what is in the pane go in the scene from further away, if it moves further than before.
    pub(super) fn stray(&mut self, by: [f32; 2]) {
        for (stray, by) in self.strays.iter_mut().zip(by) {
            if self.culls && by.abs() > *stray {
                *stray = by.abs().max(STRIDE).log2().ceil().exp2();
            }
        }
    }
}

impl Label {
    /// All that the text covers, which may be more than the box it was given.
    fn reach(&self) -> Rect {
        let rows = self.paragraph.rows();
        let across = match rows <= SHORT {
            true => self.paragraph.extent().0,
            false => 0.0,
        };
        let down = rows as f32 * self.paragraph.line_height();
        let Rect { w, h, .. } = self.frame;
        let [x, y] = self.origin;
        match is_empty(self.frame) {
            true => Rect::default(),
            false => Rect::new(x, y, w.max(across), h.max(down)),
        }
    }

    /// The rows that go in the scene when what is in `lit`, or everything, does.
    fn rows_in(&self, lit: Option<Rect>) -> Range<usize> {
        let rows = self.paragraph.rows();
        let Some(lit) = lit else { return 0..rows };
        if !overlap(self.reach(), lit) {
            return 0..0;
        }
        if rows <= SHORT {
            return 0..rows;
        }
        let height = self.paragraph.line_height();
        let row = |y: f32| ((y - self.origin[1]) / height).max(0.0);
        let first = row(lit.y).floor() as usize;
        let last = row(lit.y + lit.h).ceil() as usize;
        first.min(rows)..last.min(rows)
    }
}

impl Host {
    /// Lists something of a pane that is in the scene only while it is near sight.
    pub(super) fn hold(&mut self, pane: usize, thing: Thing) {
        if !self.panes[pane].culls {
            return;
        }
        let holds = &self.panes[pane].holds;
        if holds.len() >= CROWD && holds.len() == holds.capacity() {
            self.forget_the_gone(pane);
        }
        self.panes[pane].holds.push(thing);
    }

    fn forget_the_gone(&mut self, pane: usize) {
        let mut holds = std::mem::take(&mut self.panes[pane].holds);
        holds.sort_unstable();
        holds.dedup();
        holds.retain(|thing| self.pane_with(*thing) == Some(pane));
        self.panes[pane].holds = holds;
    }

    pub(super) fn pane_with(&self, thing: Thing) -> Option<usize> {
        match thing {
            Thing::Text(label) => self.labels[label].as_ref()?.pane,
            Thing::Image(node) => self.pane_of_image(node),
        }
    }

    /// Whether a pane has everything in it in the scene, wherever it is.
    pub(super) fn shows_all(&self, pane: Option<usize>) -> bool {
        pane.is_none_or(|pane| !self.panes[pane].culls)
    }

    /// The part of a scroll element's box that may be in sight: near it, for one inside another.
    fn box_near_sight(&self, index: usize) -> Rect {
        let pane = &self.panes[index];
        let frame = pane.node.map_or(Rect::default(), |node| self.frames[node]);
        let outer = &self.panes[pane.parent];
        match outer.lit.filter(|_| outer.culls) {
            Some(lit) => intersection(frame, lit),
            None => frame,
        }
    }

    /// What of its content a scroll element shows when it is scrolled this far, pull included.
    fn seen_at(&self, index: usize, scrolled: f64) -> Rect {
        let pane = &self.panes[index];
        let seen = self.box_near_sight(index);
        let by = (scrolled - pane.base) as f32;
        stretched(seen, pane.axis, -by, by)
    }

    /// Whether what a gliding element shows when it is scrolled this far is in the scene.
    pub(super) fn is_lit_at(&self, index: usize, scrolled: f64) -> bool {
        let pane = &self.panes[index];
        let lit = pane.lit.filter(|_| pane.culls && !pane.holds.is_empty());
        lit.is_none_or(|lit| {
            let seen = self.seen_at(index, scrolled);
            is_empty(seen) || covers(lit, seen)
        })
    }

    /// Where the content of a pane goes in the scene from now on, if that has to change.
    fn wanted_light(&self, index: usize) -> Option<Rect> {
        let pane = &self.panes[index];
        if pane.node.is_none() {
            let outer = self.panes[pane.parent].lit.unwrap_or_default();
            let wanted = match is_empty(outer) {
                true => outer,
                false => {
                    let [across, down] = pane.strays;
                    let wide = stretched(outer, Axis::Horizontal, across, across);
                    stretched(wide, Axis::Vertical, down, down)
                }
            };
            return (pane.lit != Some(wanted)).then_some(wanted);
        }
        let (least, most) = self.reach_of(index);
        let (from, to) = (self.seen_at(index, least), self.seen_at(index, most));
        let ahead = pane.axis.component(to.x - from.x, to.y - from.y);
        let seen = stretched(from, pane.axis, 0.0, ahead);
        if is_empty(seen) {
            return (pane.lit != Some(Rect::default())).then(Rect::default);
        }
        if pane.lit.is_some_and(|lit| covers(lit, seen)) {
            return None;
        }
        let margin = match pane.extent > 0.0 {
            true => MARGIN * pane.axis.component(from.w, from.h),
            false => 0.0,
        };
        Some(stretched(seen, pane.axis, margin, margin))
    }

    /// Puts in the scene what came near sight and what was placed there, and takes out the rest.
    pub(super) fn light(&mut self, scene: &mut Scene, scale: f32) {
        for at in 0..self.pane_order.len() {
            let index = self.pane_order[at];
            if self.panes[index].culls
                && let Some(lit) = self.wanted_light(index)
            {
                self.panes[index].lit = Some(lit);
                if !self.panes[index].holds.is_empty() {
                    self.relight(scene, index, scale);
                }
            }
        }
        let mut placed = std::mem::take(&mut self.unlit);
        for thing in placed.drain(..) {
            self.light_thing(scene, thing, scale);
        }
        self.unlit = placed;
    }

    /// Goes over all of a pane, first what leaves the scene so that what comes takes its slots.
    fn relight(&mut self, scene: &mut Scene, index: usize, scale: f32) {
        self.forget_the_gone(index);
        let holds = std::mem::take(&mut self.panes[index].holds);
        let lit = self.panes[index].lit.unwrap_or_default();
        let (near, far): (Vec<Thing>, Vec<Thing>) = holds
            .iter()
            .partition(|thing| overlap(self.reach_of_thing(**thing), lit));
        for thing in far.into_iter().chain(near) {
            self.light_thing(scene, thing, scale);
        }
        self.panes[index].holds = holds;
    }

    fn reach_of_thing(&self, thing: Thing) -> Rect {
        match thing {
            Thing::Text(label) => {
                let label = self.labels[label].as_ref();
                label.map_or(Rect::default(), Label::reach)
            }
            Thing::Image(node) => self.frames[node],
        }
    }

    pub(super) fn light_thing(&mut self, scene: &mut Scene, thing: Thing, scale: f32) {
        let Some(pane) = self.pane_with(thing) else {
            return;
        };
        let pane = &self.panes[pane];
        let lit = pane.culls.then(|| pane.lit.unwrap_or_default());
        match thing {
            Thing::Text(label) => self.light_text(scene, label, lit, scale),
            Thing::Image(node) => {
                let near = lit.is_none_or(|lit| overlap(self.frames[node], lit));
                self.place_picture(scene, node, near, scale);
            }
        }
    }

    /// Puts the rows of a text that are in `lit` where they go in the scene, or all without one.
    fn light_text(&mut self, scene: &mut Scene, label: usize, lit: Option<Rect>, scale: f32) {
        let Some(text) = self.text.as_mut() else {
            return;
        };
        let label = self.labels[label].as_mut().expect("mounted label");
        let rows = match is_empty(label.frame) {
            true => 0..0,
            false => label.rows_in(lit),
        };
        let [x, y] = label.origin;
        let shape = (label.frame.w, scale);
        if rows.is_empty() {
            let layer = &mut scene[label.layer];
            for (glyph, _) in label.glyphs.drain(..) {
                layer.glyphs.remove(glyph);
            }
            for (picture, _) in label.pictures.drain(..) {
                layer.pictures.remove(picture);
            }
            label.shaped_for = None;
        } else if label.stale || label.shaped_for != Some(shape) || label.rows != rows {
            let emitted = &mut self.emitted;
            text.emit(&label.paragraph, rows.clone(), scale, scene, emitted);
            let layer = &mut scene[label.layer];
            let (mut masks, mut colors) = (0, 0);
            for (relative, ink) in emitted.drain(..) {
                let rect = relative.at(x + relative.x, y + relative.y);
                match ink {
                    Ink::Mask(style) => {
                        let (all, own) = (&mut layer.glyphs, &mut label.glyphs);
                        keep(all, own, masks, rect, style, relative);
                        masks += 1;
                    }
                    Ink::Color(style) => {
                        let (all, own) = (&mut layer.pictures, &mut label.pictures);
                        keep(all, own, colors, rect, style, relative);
                        colors += 1;
                    }
                }
            }
            for (glyph, _) in label.glyphs.drain(masks..) {
                layer.glyphs.remove(glyph);
            }
            for (picture, _) in label.pictures.drain(colors..) {
                layer.pictures.remove(picture);
            }
            label.stale = false;
            label.shaped_for = Some(shape);
        } else if label.drawn_at != label.origin {
            let layer = &mut scene[label.layer];
            for (glyph, relative) in &label.glyphs {
                let (x, y) = (x + relative.x, y + relative.y);
                layer.glyphs.set_position(*glyph, x, y);
            }
            for (picture, relative) in &label.pictures {
                let (x, y) = (x + relative.x, y + relative.y);
                layer.pictures.set_position(*picture, x, y);
            }
        }
        label.rows = rows;
        label.drawn_at = label.origin;
    }
}
