//! What is in the scene of the text and images inside scroll elements: only what is near sight.

use std::ops::Range;
use std::time::Duration;

use aratu_layout::Axis;
use aratu_scene::{GlyphStyle, ImageStyle, Layer, Rect, Scene, SlotId, Store};
use aratu_text::{Change, EmittedGlyph, Ink};

use super::Host;
use super::labels::Label;
use super::panes::{Pane, Turn};
use super::placing::intersection;

/// Rows of a text up to which it goes in the scene whole when any of it is near sight.
const SHORT: usize = 4;
/// The least a pane is taken to move by, in points; each time it goes further, twice as much.
const STRIDE: f32 = 64.0;
/// How much further than what shows the content of a scroll element is lit, in lengths of its box.
const MARGIN: f32 = 0.125;
/// How much further than text images are made, which takes a while, in lengths of what is lit.
const SOONER: f32 = 0.3;
/// How long before it shows the way of a gliding element is lit, at most.
const AHEAD: Duration = Duration::from_millis(200);
/// Things a pane lists before it looks for ones that are gone among them.
const CROWD: usize = 64;
/// Pixels to the em past which a text grown in sight is drawn no finer, for the atlas to hold it.
const LARGEST_EM: f32 = 256.0;
/// What an element that turns, grows or slides lights when its box is near sight: all it holds.
const EVERYWHERE: Rect = Rect::new(-1e9, -1e9, 2e9, 2e9);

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Thing {
    Text(usize),
    Image(usize),
}

/// A thing as a number, for long lists of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Held(usize);

impl From<Thing> for Held {
    fn from(thing: Thing) -> Self {
        Self(match thing {
            Thing::Text(label) => 2 * label,
            Thing::Image(node) => 2 * node + 1,
        })
    }
}

impl From<Held> for Thing {
    fn from(Held(number): Held) -> Self {
        match number % 2 {
            0 => Self::Text(number / 2),
            _ => Self::Image(number / 2),
        }
    }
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
    /// Takes the text out of the scene.
    pub(super) fn leave(&mut self, layer: &mut Layer) {
        keep(&mut layer.glyphs, &mut self.glyphs, &(0..0));
        keep(&mut layer.pictures, &mut self.pictures, &(0..0));
    }

    /// Puts what was emitted in the place of all the label had, or had of some rows.
    fn show(&mut self, layer: &mut Layer, rows: Option<&Range<usize>>, emitted: &[EmittedGlyph]) {
        let every = [self.glyphs.len(), self.pictures.len()].map(|count| 0..count);
        let [glyphs, pictures] = match rows {
            Some(rows) => [places(&self.glyphs, rows), places(&self.pictures, rows)],
            None => every,
        };
        let at = self.origin;
        let (masks, colors) = (masks(emitted), colors(emitted));
        replace(&mut layer.glyphs, &mut self.glyphs, glyphs, masks, at);
        replace(
            &mut layer.pictures,
            &mut self.pictures,
            pictures,
            colors,
            at,
        );
    }

    /// What the label holds on to for its text and what it has in the scene.
    pub(super) fn bytes(&self) -> usize {
        self.content.capacity()
            + self.glyphs.capacity() * size_of::<Kept<GlyphStyle>>()
            + self.pictures.capacity() * size_of::<Kept<ImageStyle>>()
    }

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
        self.panes[pane].holds.push(thing.into());
    }

    fn forget_the_gone(&mut self, pane: usize) {
        let mut holds = std::mem::take(&mut self.panes[pane].holds);
        holds.sort_unstable();
        holds.dedup();
        holds.retain(|held| self.pane_with((*held).into()) == Some(pane));
        self.panes[pane].holds = holds;
    }

    pub(super) fn pane_with(&self, thing: Thing) -> Option<usize> {
        match thing {
            Thing::Text(label) => self.labels.all[label].as_ref()?.pane,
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
        let frame = pane
            .node
            .map_or(Rect::default(), |node| self.nodes.frames[node]);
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
            let wanted = match pane.turn {
                Some(turn) if !is_empty(wanted) => self.whole_or_none(turn, wanted),
                _ => wanted,
            };
            return (pane.lit != Some(wanted)).then_some(wanted);
        }
        let (least, most) = self.reach_of(index, AHEAD);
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

    /// All that an element that turns, grows or slides holds while a box thrice its own is near.
    fn whole_or_none(&self, turn: Turn, near: Rect) -> Rect {
        let Rect { x, y, w, h } = self.nodes.frames[turn.node];
        let around = Rect::new(x - w, y - h, 3.0 * w, 3.0 * h);
        match overlap(around, near) {
            true => EVERYWHERE,
            false => Rect::default(),
        }
    }

    /// Puts in the scene what came near sight and what was placed there, and takes out the rest.
    pub(super) fn light(&mut self, scene: &mut Scene, scale: f32) {
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if self.panes[index].culls
                && let Some(lit) = self.wanted_light(index)
            {
                self.panes[index].lit = Some(lit);
                if !self.panes[index].holds.is_empty() {
                    self.relight(scene, index, scale);
                }
            }
        }
        let mut placed = std::mem::take(&mut self.due.unlit);
        for thing in placed.drain(..) {
            self.light_thing(scene, thing, scale);
        }
        self.due.unlit = placed;
    }

    /// Goes over all of a pane, first what leaves the scene so that what comes takes its slots.
    fn relight(&mut self, scene: &mut Scene, index: usize, scale: f32) {
        self.forget_the_gone(index);
        let holds = std::mem::take(&mut self.panes[index].holds);
        let pane = &self.panes[index];
        let is_near = |held: &&Held| self.is_near(pane, (**held).into());
        let (near, far): (Vec<Held>, Vec<Held>) = holds.iter().partition(is_near);
        for held in far.into_iter().chain(near) {
            self.light_thing(scene, held.into(), scale);
        }
        self.panes[index].holds = holds;
    }

    /// Whether something in a pane is lit, or an image is about to be.
    fn is_near(&self, pane: &Pane, thing: Thing) -> bool {
        let lit = pane.lit.unwrap_or_default();
        match thing {
            Thing::Text(label) => {
                let label = self.labels.all[label].as_ref();
                label.is_some_and(|label| overlap(label.reach(), lit))
            }
            Thing::Image(node) => {
                let sooner = SOONER * pane.axis.component(lit.w, lit.h);
                let lit = stretched(lit, pane.axis, sooner, sooner);
                overlap(self.nodes.frames[node], lit)
            }
        }
    }

    pub(super) fn light_thing(&mut self, scene: &mut Scene, thing: Thing, scale: f32) {
        let Some(pane) = self.pane_with(thing) else {
            return;
        };
        let pane = &self.panes[pane];
        match thing {
            Thing::Text(label) => {
                let lit = pane.culls.then(|| pane.lit.unwrap_or_default());
                let size = self.labels.all[label]
                    .as_ref()
                    .map_or(0.0, |label| label.paragraph.style().size);
                let detail = pane.detail.min((LARGEST_EM / (size * scale)).max(1.0));
                self.light_text(scene, label, lit, scale * detail);
            }
            Thing::Image(node) => {
                let near = !pane.culls || self.is_near(pane, thing);
                let detail = pane.detail;
                self.place_picture(scene, node, near, scale, detail);
            }
        }
    }

    /// Puts the rows of a text that are in `lit` where they go in the scene, or all without one.
    fn light_text(&mut self, scene: &mut Scene, label: usize, lit: Option<Rect>, scale: f32) {
        let Some(text) = self.labels.system.as_mut() else {
            return;
        };
        let label = self.labels.all[label].as_mut().expect("mounted label");
        let rows = match is_empty(label.frame) {
            true => 0..0,
            false => label.rows_in(lit),
        };
        let change = label.paragraph.take_change();
        let shape = (label.paragraph.alignment_width(), scale);
        let as_shown = change != Change::All && label.shown_for == Some(shape);
        let stay = match as_shown {
            true => rows.start.max(label.rows.start)..rows.end.min(label.rows.end),
            false => 0..0,
        };
        let emitted = &mut self.labels.emitted;
        let at = label.origin;
        if rows.is_empty() {
            label.leave(&mut scene[label.layer]);
        } else if stay.is_empty() {
            text.emit(&label.paragraph, rows.clone(), scale, scene, emitted);
            label.show(&mut scene[label.layer], None, emitted);
        } else {
            let layer = &mut scene[label.layer];
            if label.rows != rows {
                keep(&mut layer.glyphs, &mut label.glyphs, &stay);
                keep(&mut layer.pictures, &mut label.pictures, &stay);
            }
            if label.drawn_at != at {
                shift(&mut layer.glyphs, &label.glyphs, at);
                shift(&mut layer.pictures, &label.pictures, at);
            }
            let changed = match change {
                Change::Rows(rows) => rows.start.max(stay.start)..rows.end.min(stay.end),
                Change::None | Change::All => 0..0,
            };
            for part in [changed, rows.start..stay.start, stay.end..rows.end] {
                if !part.is_empty() {
                    text.emit(&label.paragraph, part.clone(), scale, scene, emitted);
                    label.show(&mut scene[label.layer], Some(&part), emitted);
                }
            }
        }
        label.shown_for = (!rows.is_empty()).then_some(shape);
        label.rows = rows;
        label.drawn_at = label.origin;
    }
}

/// An instance that a label has in the scene: its place from the label's corner, and its row.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kept<S> {
    pub(super) slot: SlotId<S>,
    at: [f32; 2],
    row: u32,
}

fn masks(emitted: &[EmittedGlyph]) -> impl Iterator<Item = (&EmittedGlyph, GlyphStyle)> {
    emitted.iter().filter_map(|one| match one.ink {
        Ink::Mask(style) => Some((one, style)),
        Ink::Color(_) => None,
    })
}

fn colors(emitted: &[EmittedGlyph]) -> impl Iterator<Item = (&EmittedGlyph, ImageStyle)> {
    emitted.iter().filter_map(|one| match one.ink {
        Ink::Mask(_) => None,
        Ink::Color(style) => Some((one, style)),
    })
}

/// Where a label has what it has of some rows, or would have it.
fn places<S>(kept: &[Kept<S>], rows: &Range<usize>) -> Range<usize> {
    let before = |end: usize| kept.partition_point(|one| (one.row as usize) < end);
    before(rows.start)..before(rows.end)
}

/// Puts what was emitted in some places of what a label has, in the slots it had there.
fn replace<'a, S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &mut Vec<Kept<S>>,
    places: Range<usize>,
    mut emitted: impl Iterator<Item = (&'a EmittedGlyph, S)>,
    [x, y]: [f32; 2],
) {
    let mut next = places.start;
    let place = |rect: Rect| rect.at(x + rect.x, y + rect.y);
    for old in &mut kept[places.clone()] {
        let Some((EmittedGlyph { rect, row, .. }, style)) = emitted.next() else {
            break;
        };
        store.set_rect(old.slot, place(*rect));
        store.set_style(old.slot, style);
        (old.at, old.row) = ([rect.x, rect.y], *row);
        next += 1;
    }
    if next < places.end {
        for gone in kept.drain(next..places.end) {
            store.remove(gone.slot);
        }
        return;
    }
    let more = emitted.map(|(EmittedGlyph { rect, row, .. }, style)| Kept {
        slot: store.insert(place(*rect), style),
        at: [rect.x, rect.y],
        row: *row,
    });
    kept.splice(next..next, more);
}

/// Takes out all that a label has in other rows.
fn keep<S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &mut Vec<Kept<S>>,
    rows: &Range<usize>,
) {
    let Range { start, end } = places(kept, rows);
    for gone in kept.drain(end..) {
        store.remove(gone.slot);
    }
    for gone in kept.drain(..start) {
        store.remove(gone.slot);
    }
}

/// RegionMoves all that a label has to where its corner is.
fn shift<S: Copy + Default + PartialEq>(store: &mut Store<S>, kept: &[Kept<S>], [x, y]: [f32; 2]) {
    for one in kept {
        store.set_position(one.slot, x + one.at[0], y + one.at[1]);
    }
}
