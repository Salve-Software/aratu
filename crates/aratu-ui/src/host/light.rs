//! Keeps in the scene only the text and images near the visible area of their scroll element.

use std::ops::Range;
use std::time::Duration;

use aratu_layout::Axis;
use aratu_scene::{GlyphStyle, ImageStyle, Layer, Rect, Scene, SlotId, Store};
use aratu_text::{Change, EmittedGlyph, Ink};

use super::Host;
use super::labels::Label;
use super::panes::{BoxTransform, Pane};
use super::placing::intersection;

const MAX_WHOLE_ROWS: usize = 4;
const MIN_STRIDE: f32 = 64.0;
const CULL_MARGIN: f32 = 0.125;
const IMAGE_MARGIN: f32 = 0.3;
const GLIDE_LEAD: Duration = Duration::from_millis(200);
const SWEEP_THRESHOLD: usize = 64;
const MAX_PIXELS_PER_EM: f32 = 256.0;
const EVERYWHERE: Rect = Rect::new(-1e9, -1e9, 2e9, 2e9);

#[cfg(test)]
thread_local! {
    pub(super) static CULLING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub(super) fn may_cull() -> bool {
    #[cfg(test)]
    return CULLING.get();
    #[cfg(not(test))]
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CulledItem {
    Text(usize),
    Image(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PackedItem(usize);

impl From<CulledItem> for PackedItem {
    fn from(thing: CulledItem) -> Self {
        Self(match thing {
            CulledItem::Text(label) => 2 * label,
            CulledItem::Image(node) => 2 * node + 1,
        })
    }
}

impl From<PackedItem> for CulledItem {
    fn from(PackedItem(number): PackedItem) -> Self {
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

fn stretched(rect: Rect, axis: Axis, back: f32, on: f32) -> Rect {
    match axis {
        Axis::Horizontal => Rect::new(rect.x - back, rect.y, rect.w + back + on, rect.h),
        Axis::Vertical => Rect::new(rect.x, rect.y - back, rect.w, rect.h + back + on),
    }
}

impl Pane {
    pub(super) fn widen_stride(&mut self, by: [f32; 2]) {
        for (stray, by) in self.strays.iter_mut().zip(by) {
            if self.culls && by.abs() > *stray {
                *stray = by.abs().max(MIN_STRIDE).log2().ceil().exp2();
            }
        }
    }
}

impl Label {
    pub(super) fn remove_glyphs(&mut self, layer: &mut Layer) {
        retain_rows(&mut layer.glyphs, &mut self.glyphs, &(0..0));
        retain_rows(&mut layer.pictures, &mut self.pictures, &(0..0));
    }

    fn show_glyphs(
        &mut self,
        layer: &mut Layer,
        rows: Option<&Range<usize>>,
        emitted: &[EmittedGlyph],
    ) {
        let every = [self.glyphs.len(), self.pictures.len()].map(|count| 0..count);
        let [glyphs, pictures] = match rows {
            Some(rows) => [places(&self.glyphs, rows), places(&self.pictures, rows)],
            None => every,
        };
        let at = self.origin;
        let (masks, colors) = (masks(emitted), colors(emitted));
        replace_instances(&mut layer.glyphs, &mut self.glyphs, glyphs, masks, at);
        replace_instances(
            &mut layer.pictures,
            &mut self.pictures,
            pictures,
            colors,
            at,
        );
    }

    pub(super) fn byte_size(&self) -> usize {
        self.content.capacity()
            + self.glyphs.capacity() * size_of::<Instance<GlyphStyle>>()
            + self.pictures.capacity() * size_of::<Instance<ImageStyle>>()
    }

    fn bounds(&self) -> Rect {
        let rows = self.paragraph.rows();
        let across = match rows <= MAX_WHOLE_ROWS {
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

    fn visible_rows(&self, lit: Option<Rect>) -> Range<usize> {
        let rows = self.paragraph.rows();
        let Some(lit) = lit else { return 0..rows };
        if !overlap(self.bounds(), lit) {
            return 0..0;
        }
        if rows <= MAX_WHOLE_ROWS {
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
    pub(super) fn track_item(&mut self, pane: usize, thing: CulledItem) {
        if !self.panes[pane].culls {
            return;
        }
        let holds = &self.panes[pane].culled_items;
        if holds.len() >= SWEEP_THRESHOLD && holds.len() == holds.capacity() {
            self.drop_removed_items(pane);
        }
        self.panes[pane].culled_items.push(thing.into());
    }

    fn drop_removed_items(&mut self, pane: usize) {
        let mut holds = std::mem::take(&mut self.panes[pane].culled_items);
        holds.sort_unstable();
        holds.dedup();
        holds.retain(|held| self.pane_with((*held).into()) == Some(pane));
        self.panes[pane].culled_items = holds;
    }

    pub(super) fn pane_with(&self, thing: CulledItem) -> Option<usize> {
        match thing {
            CulledItem::Text(label) => self.labels.all[label].as_ref()?.pane,
            CulledItem::Image(node) => self.pane_of_image(node),
        }
    }

    pub(super) fn is_never_culled(&self, pane: Option<usize>) -> bool {
        pane.is_none_or(|pane| !self.panes[pane].culls)
    }

    fn visible_box(&self, index: usize) -> Rect {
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

    fn visible_content(&self, index: usize, scrolled: f64) -> Rect {
        let pane = &self.panes[index];
        let seen = self.visible_box(index);
        let by = (scrolled - pane.base) as f32;
        stretched(seen, pane.axis, -by, by)
    }

    pub(super) fn is_drawn_at(&self, index: usize, scrolled: f64) -> bool {
        let pane = &self.panes[index];
        let lit = pane
            .lit
            .filter(|_| pane.culls && !pane.culled_items.is_empty());
        lit.is_none_or(|lit| {
            let seen = self.visible_content(index, scrolled);
            is_empty(seen) || covers(lit, seen)
        })
    }

    fn cull_rect(&self, index: usize) -> Option<Rect> {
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
            let wanted = match pane.transform_values {
                Some(turn) if !is_empty(wanted) => self.all_or_nothing(turn, wanted),
                _ => wanted,
            };
            return (pane.lit != Some(wanted)).then_some(wanted);
        }
        let (least, most) = self.scroll_range(index, GLIDE_LEAD);
        let (from, to) = (
            self.visible_content(index, least),
            self.visible_content(index, most),
        );
        let ahead = pane.axis.component(to.x - from.x, to.y - from.y);
        let seen = stretched(from, pane.axis, 0.0, ahead);
        if is_empty(seen) {
            return (pane.lit != Some(Rect::default())).then(Rect::default);
        }
        if pane.lit.is_some_and(|lit| covers(lit, seen)) {
            return None;
        }
        let margin = match pane.extent > 0.0 {
            true => CULL_MARGIN * pane.axis.component(from.w, from.h),
            false => 0.0,
        };
        Some(stretched(seen, pane.axis, margin, margin))
    }

    fn all_or_nothing(&self, turn: BoxTransform, near: Rect) -> Rect {
        let Rect { x, y, w, h } = self.nodes.frames[turn.node];
        let around = Rect::new(x - w, y - h, 3.0 * w, 3.0 * h);
        match overlap(around, near) {
            true => EVERYWHERE,
            false => Rect::default(),
        }
    }

    pub(super) fn update_culling(&mut self, scene: &mut Scene, scale: f32) {
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if self.panes[index].culls
                && let Some(lit) = self.cull_rect(index)
            {
                self.panes[index].lit = Some(lit);
                if !self.panes[index].culled_items.is_empty() {
                    self.recull(scene, index, scale);
                }
            }
        }
        let mut placed = std::mem::take(&mut self.pending.unlit);
        for thing in placed.drain(..) {
            self.cull_item(scene, thing, scale);
        }
        self.pending.unlit = placed;
    }

    fn recull(&mut self, scene: &mut Scene, index: usize, scale: f32) {
        self.drop_removed_items(index);
        let holds = std::mem::take(&mut self.panes[index].culled_items);
        let pane = &self.panes[index];
        let is_near = |held: &&PackedItem| self.is_near(pane, (**held).into());
        let (near, far): (Vec<PackedItem>, Vec<PackedItem>) = holds.iter().partition(is_near);
        for held in far.into_iter().chain(near) {
            self.cull_item(scene, held.into(), scale);
        }
        self.panes[index].culled_items = holds;
    }

    fn is_near(&self, pane: &Pane, thing: CulledItem) -> bool {
        let lit = pane.lit.unwrap_or_default();
        match thing {
            CulledItem::Text(label) => {
                let label = self.labels.all[label].as_ref();
                label.is_some_and(|label| overlap(label.bounds(), lit))
            }
            CulledItem::Image(node) => {
                let sooner = IMAGE_MARGIN * pane.axis.component(lit.w, lit.h);
                let lit = stretched(lit, pane.axis, sooner, sooner);
                overlap(self.nodes.frames[node], lit)
            }
        }
    }

    pub(super) fn cull_item(&mut self, scene: &mut Scene, thing: CulledItem, scale: f32) {
        let Some(pane) = self.pane_with(thing) else {
            return;
        };
        let pane = &self.panes[pane];
        match thing {
            CulledItem::Text(label) => {
                let lit = pane.culls.then(|| pane.lit.unwrap_or_default());
                let size = self.labels.all[label]
                    .as_ref()
                    .map_or(0.0, |label| label.paragraph.style().size);
                let detail = pane
                    .detail
                    .min((MAX_PIXELS_PER_EM / (size * scale)).max(1.0));
                self.cull_text(scene, label, lit, scale * detail);
            }
            CulledItem::Image(node) => {
                let near = !pane.culls || self.is_near(pane, thing);
                let detail = pane.detail;
                self.place_picture(scene, node, near, scale, detail);
            }
        }
    }

    fn cull_text(&mut self, scene: &mut Scene, label: usize, lit: Option<Rect>, scale: f32) {
        let Some(text) = self.labels.system.as_mut() else {
            return;
        };
        let label = self.labels.all[label].as_mut().expect("mounted label");
        let rows = match is_empty(label.frame) {
            true => 0..0,
            false => label.visible_rows(lit),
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
            label.remove_glyphs(&mut scene[label.layer]);
        } else if stay.is_empty() {
            text.emit(&label.paragraph, rows.clone(), scale, scene, emitted);
            label.show_glyphs(&mut scene[label.layer], None, emitted);
        } else {
            let layer = &mut scene[label.layer];
            if label.rows != rows {
                retain_rows(&mut layer.glyphs, &mut label.glyphs, &stay);
                retain_rows(&mut layer.pictures, &mut label.pictures, &stay);
            }
            if label.drawn_at != at {
                move_instances(&mut layer.glyphs, &label.glyphs, at);
                move_instances(&mut layer.pictures, &label.pictures, at);
            }
            let changed = match change {
                Change::Rows(rows) => rows.start.max(stay.start)..rows.end.min(stay.end),
                Change::None | Change::All => 0..0,
            };
            for part in [changed, rows.start..stay.start, stay.end..rows.end] {
                if !part.is_empty() {
                    text.emit(&label.paragraph, part.clone(), scale, scene, emitted);
                    label.show_glyphs(&mut scene[label.layer], Some(&part), emitted);
                }
            }
        }
        label.shown_for = (!rows.is_empty()).then_some(shape);
        label.rows = rows;
        label.drawn_at = label.origin;
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Instance<S> {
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

fn places<S>(kept: &[Instance<S>], rows: &Range<usize>) -> Range<usize> {
    let before = |end: usize| kept.partition_point(|one| (one.row as usize) < end);
    before(rows.start)..before(rows.end)
}

fn replace_instances<'a, S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &mut Vec<Instance<S>>,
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
    let more = emitted.map(|(EmittedGlyph { rect, row, .. }, style)| Instance {
        slot: store.insert(place(*rect), style),
        at: [rect.x, rect.y],
        row: *row,
    });
    kept.splice(next..next, more);
}

fn retain_rows<S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &mut Vec<Instance<S>>,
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

fn move_instances<S: Copy + Default + PartialEq>(
    store: &mut Store<S>,
    kept: &[Instance<S>],
    [x, y]: [f32; 2],
) {
    for one in kept {
        store.set_position(one.slot, x + one.at[0], y + one.at[1]);
    }
}
