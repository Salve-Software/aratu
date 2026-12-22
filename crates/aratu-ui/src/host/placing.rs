//! From what changed to the scene: the layout, and a place for each node that needs another.

use aratu_scene::{Rect, Scene};
use aratu_shell::trace::within;

use super::baking::{is_told, thaw};
use super::ending::laggards;
use super::keys::{come_in, name_rows};
use super::light::Thing;
use super::regions::mount_wanted;
use super::rows::recycle;
use super::scrolling::publish;
use super::{Host, with};
use crate::animation::spring_back;
use crate::clock;

/// How many pixels thick a box is taken for a line up to.
const LINE: f32 = 8.0;

/// Frames told one by one after a change took the motion back, in case more changes follow.
const RESTLESS: u8 = 2;

impl Host {
    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
        if self.panes.is_empty() {
            return 0;
        }
        self.compact_if_due(clock::now());
        let mut placed = 0;
        if self.layout_dirty || self.view != (width, height, scale) {
            let rescaled = self.view.2 != scale;
            self.still = self.view != (width, height, scale);
            self.revealing |= self.still;
            self.view = (width, height, scale);
            self.lifted = false;
            within(c"layout", || {
                loop {
                    self.layout_dirty = false;
                    self.lay_out(width, height);
                    self.measure_rows();
                    if !self.layout_dirty {
                        break;
                    }
                }
            });
            placed = within(c"place", || self.place(scene, scale, rescaled));
            self.still = false;
            self.scroll_dirty = true;
        } else if std::mem::take(&mut self.lifted) {
            placed = self.place(scene, scale, false);
        }
        if std::mem::take(&mut self.revealing) && self.focused.is_some() {
            self.reveal_caret();
        }
        let moved = std::mem::take(&mut self.scroll_dirty);
        if moved {
            self.place_panes(scene, scale);
        }
        if moved || !self.unlit.is_empty() || !self.glides.is_empty() {
            within(c"light", || self.light(scene, scale));
        }
        for label in self.recolored.drain(..) {
            let Some(label) = &self.labels[label] else {
                continue;
            };
            let glyphs = &mut scene[label.layer].glyphs;
            for glyph in &label.glyphs {
                if let Some(mut style) = glyphs.style(glyph.slot) {
                    style.color = label.paragraph.color();
                    glyphs.set_style(glyph.slot, style);
                }
            }
        }
        for node in self.restyled.drain(..) {
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
        }
        for node in std::mem::take(&mut self.retrimmed) {
            self.place_trim(scene, node, snap(self.frames[node], scale), scale);
        }
        for at in 0..self.reimaged.len() {
            self.light_thing(scene, Thing::Image(self.reimaged[at]), scale);
        }
        self.reimaged.clear();
        if self.is_due_to_sharpen(clock::now()) {
            self.sharpen(scene, scale);
        }
        self.take_decoded(scene, scale);
        self.place_fields(scene, scale);
        self.place_mark(scene, scale);
        placed
    }

    /// Whether the next flush has panes to place or may find some to.
    fn moves_panes(&self, width: f32, height: f32, scale: f32) -> bool {
        let resized = self.view != (width, height, scale);
        resized || self.layout_dirty || self.lifted || self.scroll_dirty || self.regions_dirty
    }

    fn place(&mut self, scene: &mut Scene, scale: f32, everything: bool) -> usize {
        let mut placed = 0;
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend(self.departing_nodes());
        pending.push(0);
        while let Some(node) = pending.pop() {
            let [x, y, w, h] = self.tree.place(node);
            let (parent, [x, y]) = match self.departing_from(node) {
                Some((container, place)) => (Some(container), place),
                None => (self.tree.parent(node), [x, y]),
            };
            let origin = parent.map_or(Rect::default(), |parent| self.frames[parent]);
            let frame = Rect::new(origin.x + x, origin.y + y + self.lifts[node], w, h);
            if !self.shifts.is_empty() {
                self.follow_place(scene, node, [x, y], frame);
            }
            let before = self.frames[node];
            let inherited = parent.is_some_and(|parent| self.resized[parent]);
            if !(everything || inherited || self.touched[node] || frame != before) {
                continue;
            }
            let first = pending.len();
            pending.extend(self.tree.children(node));
            pending[first..].reverse();
            placed += 1;
            self.frames[node] = frame;
            self.touched[node] = false;
            self.resized[node] = frame.w != before.w || frame.h != before.h;

            let rect = snap(frame, scale);
            if let Some((layer, quad)) = self.quads[node] {
                scene[layer].quads.set_rect(quad, rect);
            }
            if self.noted[node] {
                self.place_trim(scene, node, rect, scale);
                self.place_guest(scene, node, scale);
            }
            if let Some(label) = self.label_of[node] {
                let [left, top, right, bottom] = self.tree.style(node).padding;
                let content = Rect::new(
                    frame.x + left,
                    frame.y + top,
                    (frame.w - left - right).max(0.0),
                    (frame.h - top - bottom).max(0.0),
                );
                self.place_label(label, content, scale);
                self.place_thing(scene, Thing::Text(label), scale);
            }
            if self.picture_of[node].is_some() {
                self.place_thing(scene, Thing::Image(node), scale);
            }
            if let Some(pane) = self.pane_of[node] {
                self.panes[pane].stale = true;
            }
            if let Some(pane) = self.moved_of[node]
                && self.panes[pane].turn.is_some()
            {
                self.scroll_dirty = true;
            }
        }
        self.pending = pending;
        self.renewed.clear();
        placed
    }

    /// Puts something that got its place in the scene, now or once it is known what is in sight.
    fn place_thing(&mut self, scene: &mut Scene, thing: Thing, scale: f32) {
        match self.shows_all(self.pane_with(thing)) {
            true => self.light_thing(scene, thing, scale),
            false => self.unlit.push(thing),
        }
    }
}

pub(super) fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// Rounds the edges of the box to the nearest physical pixel, but for one as thin as a line, which
/// is as thick wherever it ends.
pub(super) fn snap(frame: Rect, scale: f32) -> Rect {
    let edge = |value: f32| (value * scale).round() / scale;
    let side = |from: f32, length: f32| {
        let (start, end, pixels) = (edge(from), edge(from + length), length * scale);
        match pixels > 0.0 && pixels < LINE {
            true => {
                let thick = pixels.round().max(1.0) / scale;
                (end - thick, thick)
            }
            false => (start, end - start),
        }
    };
    let ((x, w), (y, h)) = (side(frame.x, frame.w), side(frame.y, frame.h));
    Rect { x, y, w, h }
}

/// Applies what changed to the scene and returns how many nodes had to be placed again.
pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    publish();
    if is_told() && with(|host| host.moves_panes(width, height, scale)) {
        thaw();
        with(|host| host.restless = RESTLESS);
    }
    let mut placed = 0;
    loop {
        while with(|host| host.regions_dirty) {
            mount_wanted(scene, |host, scene, wanted| {
                host.settle_regions(scene, wanted)
            });
        }
        placed += with(|host| host.flush(scene, width, height, scale));
        if !recycle(scene) {
            break;
        }
    }
    name_rows();
    let (mut shifted, coming) = with(|host| {
        host.set_off_rows();
        let shifted = std::mem::take(&mut host.shifted);
        (shifted, std::mem::take(&mut host.coming))
    });
    shifted.extend(laggards());
    if !(shifted.is_empty() && coming.is_empty()) {
        spring_back(&shifted);
        come_in(coming);
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    if with(|host| std::mem::take(&mut host.strayed)) {
        thaw();
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    if publish() {
        placed += with(|host| host.flush(scene, width, height, scale));
    }
    with(|host| host.fade_thumbs(scene, clock::now()));
    placed
}
