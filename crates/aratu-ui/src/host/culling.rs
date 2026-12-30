//! Keeps in the scene only the text and images near the visible area of their scroll element.

use std::ops::Range;
use std::time::Duration;

use aratu_layout::Axis;
use aratu_scene::{GlyphStyle, ImageStyle, Layer, LazyStore, Rect, Scene, SlotId, Transform};
use aratu_text::{Change, EmittedGlyph, Ink};

use super::Host;
use super::flush::intersection;
use super::labels::{Label, LabelPlace, Spot};
use super::panes::marks::Marks;
use super::panes::{BoxTransform, Pane};
use super::way::Way;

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
    fn from(item: CulledItem) -> Self {
        Self(match item {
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

pub(super) fn is_empty(rect: Rect) -> bool {
    rect.w <= 0.0 || rect.h <= 0.0
}

pub(super) fn overlap(a: Rect, b: Rect) -> bool {
    let across = a.x < b.x + b.w && b.x < a.x + a.w;
    across && a.y < b.y + b.h && b.y < a.y + a.h && !is_empty(a) && !is_empty(b)
}

pub(super) fn thrice(Rect { x, y, w, h }: Rect) -> Rect {
    Rect::new(x - w, y - h, 3.0 * w, 3.0 * h)
}

fn covers(outer: Rect, inner: Rect) -> bool {
    let from = outer.x <= inner.x && outer.y <= inner.y;
    from && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h
}

fn widened(Rect { x, y, w, h }: Rect, by: f32) -> Rect {
    Rect::new(x - by, y - by, w + 2.0 * by, h + 2.0 * by)
}

fn stretched(rect: Rect, axis: Axis, back: f32, on: f32) -> Rect {
    match axis {
        Axis::Horizontal => Rect::new(rect.x - back, rect.y, rect.w + back + on, rect.h),
        Axis::Vertical => Rect::new(rect.x, rect.y - back, rect.w, rect.h + back + on),
    }
}

impl BoxTransform {
    // Whether it may take a box out of three times that box.
    fn goes_far(&self) -> bool {
        let is_large = |by: &f32| !(-1.0..=2.0).contains(by);
        self.radians != 0.0 || self.scale.iter().any(is_large)
    }
}

impl Pane {
    // Returns whether its content may be farther from where the layout has it than before.
    pub(super) fn widen_stride(&mut self, by: [f32; 2]) -> bool {
        let mut is_wider = false;
        for (stray, by) in self.strides.iter_mut().zip(by) {
            if self.culls && by.abs() > *stray {
                *stray = by.abs().max(MIN_STRIDE).log2().ceil().exp2();
                is_wider = true;
            }
        }
        is_wider
    }

    pub(super) fn follow_turn(&mut self, turn: BoxTransform, frame: Rect, by: [f32; 2]) -> bool {
        if !(self.culls && turn.goes_far()) {
            return self.widen_stride(by);
        }
        let middle = [frame.x + frame.w / 2.0, frame.y + frame.h / 2.0];
        let turned = Transform::around_axes(middle, turn.scale, turn.radians);
        self.widen_stride_for(turned, frame, by)
    }

    pub(super) fn follow_map(&mut self, map: Transform, frame: Rect) -> bool {
        self.culls && self.widen_stride_for(map, frame, [0.0; 2])
    }

    fn widen_stride_for(&mut self, turned: Transform, frame: Rect, by: [f32; 2]) -> bool {
        let spread = self.spread.unwrap_or(frame);
        let (shown, near) = (turned.bounds(spread), thrice(spread));
        let across = (near.x - shown.x).max(shown.x + shown.w - near.x - near.w);
        let down = (near.y - shown.y).max(shown.y + shown.h - near.y - near.h);
        self.widen_stride([by[0].abs() + across.max(0.0), by[1].abs() + down.max(0.0)])
    }
}

impl Label {
    pub(super) fn remove_glyphs(&mut self, layer: &mut Layer) {
        self.keep_glyphs(layer, &(0..0));
    }

    fn keep_glyphs(&mut self, layer: &mut Layer, rows: &Range<usize>) {
        retain_rows(&mut layer.glyphs, &mut self.glyphs, rows);
        if !self.pictures.is_empty() {
            retain_rows(&mut layer.pictures, self.pictures.make(), rows);
        }
    }

    fn show_glyphs(
        &mut self,
        layer: &mut Layer,
        rows: Option<&Range<usize>>,
        emitted: &[EmittedGlyph],
        at: [f32; 2],
    ) {
        let every = [self.glyphs.len(), self.pictures.len()].map(|count| 0..count);
        let [glyphs, pictures] = match rows {
            Some(rows) => [places(&self.glyphs, rows), places(&self.pictures, rows)],
            None => every,
        };
        let (masks, mut colors) = (masks(emitted), colors(emitted).peekable());
        replace_instances(&mut layer.glyphs, &mut self.glyphs, glyphs, masks, at);
        if !self.pictures.is_empty() || colors.peek().is_some() {
            let shown = self.pictures.make();
            replace_instances(&mut layer.pictures, shown, pictures, colors, at);
        }
    }

    pub(super) fn byte_size(&self) -> usize {
        self.paragraph.heap_size()
            + self.glyphs.capacity() * size_of::<Instance<GlyphStyle>>()
            + self.pictures.capacity() * size_of::<Instance<ImageStyle>>()
    }

    pub(super) fn bounds_in(&self, frame: Rect) -> Rect {
        if is_empty(frame) {
            return Rect::default();
        }
        let rows = self.paragraph.rows();
        let across = if rows <= MAX_WHOLE_ROWS {
            self.paragraph.extent().0
        } else {
            self.paragraph.min_width()
        };
        let down = self.paragraph.height();
        let [above, below] = self.paragraph.overhang();
        let height = frame.h.max(down) + above + below;
        Rect::new(frame.x, frame.y, frame.w.max(across), height)
    }

    fn visible_rows(&self, Spot { bounds, origin, .. }: Spot, area: Option<Rect>) -> Range<usize> {
        let rows = self.paragraph.rows();
        let area = area.unwrap_or(EVERYWHERE);
        if !overlap(bounds, area) {
            return 0..0;
        }
        if rows <= MAX_WHOLE_ROWS {
            return 0..rows;
        }
        let [above, below] = self.paragraph.overhang();
        let from = area.y - below - origin[1];
        let to = area.y + area.h + above - origin[1];
        self.paragraph.rows_between(from, to)
    }
}

impl Host {
    pub(super) fn track_item(&mut self, pane: usize, item: CulledItem) {
        if !self.panes[pane].culls {
            return;
        }
        let items = &self.panes[pane].culled_items;
        if items.len() >= SWEEP_THRESHOLD && items.len() == items.capacity() {
            self.drop_removed_items(pane);
        }
        self.panes[pane].culled_items.push(item.into());
    }

    fn drop_removed_items(&mut self, pane: usize) {
        let mut items = std::mem::take(&mut self.panes[pane].culled_items);
        items.sort_unstable();
        items.dedup();
        items.retain(|item| self.pane_with((*item).into()) == Some(pane));
        self.panes[pane].culled_items = items;
    }

    pub(super) fn pane_with(&self, item: CulledItem) -> Option<usize> {
        match item {
            CulledItem::Text(label) => Some(self.labels.spots[label].place?.pane),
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
        match outer.drawn_area.filter(|_| outer.culls) {
            Some(area) => intersection(frame, area),
            None => frame,
        }
    }

    // From the least to the most that the content goes each way.
    fn visible_between(&self, index: usize, span: impl Fn(&Way) -> (f64, f64)) -> Rect {
        let visible = self.visible_box(index);
        self.panes[index].ways().fold(visible, |visible, way| {
            let (least, most) = span(way);
            let [least, most] = [least, most].map(|at| (at - way.base) as f32);
            if way.axis == Axis::Horizontal && self.is_pane_mirrored(index) {
                stretched(visible, way.axis, most, -least)
            } else {
                stretched(visible, way.axis, -least, most)
            }
        })
    }

    pub(super) fn has_culled_items_in(&self, index: usize) -> bool {
        let has_own = |pane: usize| !self.panes[pane].culled_items.is_empty();
        let pane = &self.panes[index];
        let mut others = self.panes.order.iter().copied();
        let mut has_inside = || others.any(|pane| has_own(pane) && self.is_part_of(pane, index));
        pane.culls && (has_own(index) || pane.holds_panes && has_inside())
    }

    pub(super) fn is_drawn_at(&self, index: usize, shown: impl Fn(&Way) -> f64) -> bool {
        self.panes[index].drawn_area.is_none_or(|area| {
            let visible = self.visible_between(index, |way| (shown(way), shown(way)));
            is_empty(visible) || covers(area, visible)
        })
    }

    fn cull_rect(&self, index: usize) -> Option<Rect> {
        let pane = &self.panes[index];
        if pane.node.is_none() {
            let outer = self.panes[pane.parent].drawn_area.unwrap_or_default();
            let wanted = if is_empty(outer) {
                outer
            } else {
                let [across, down] = pane.strides;
                let wide = stretched(outer, Axis::Horizontal, across, across);
                stretched(wide, Axis::Vertical, down, down)
            };
            let wanted = match pane.spread.filter(|_| !is_empty(wanted)) {
                Some(spread) if overlap(thrice(spread), wanted) => EVERYWHERE,
                Some(_) => Rect::default(),
                None => wanted,
            };
            return (pane.drawn_area != Some(wanted)).then_some(wanted);
        }
        let visible = self.visible_between(index, |way| self.scroll_range(index, way, GLIDE_LEAD));
        if is_empty(visible) {
            return (pane.drawn_area != Some(Rect::default())).then(Rect::default);
        }
        let follows_bars = pane.end.is_some() && pane.way.content_insets != [0.0; 2];
        let moving = || {
            pane.ways()
                .filter(|way| follows_bars || way.travel.is_any())
        };
        let wanted = moving().fold(visible, |wanted, way| {
            let ahead = self.look.along(way.axis);
            stretched(wanted, way.axis, ahead, ahead)
        });
        if pane.drawn_area.is_some_and(|area| covers(area, wanted)) {
            return None;
        }
        let view = self.visible_box(index);
        Some(moving().fold(wanted, |drawn, way| {
            let margin = CULL_MARGIN * way.axis.component(view.w, view.h);
            stretched(drawn, way.axis, margin, margin)
        }))
    }

    // With what is on its way out of the pane, which is no longer in the tree under it.
    fn extent_in_pane(&self, index: usize, carried: usize) -> Rect {
        let is_in_it = |node: &usize| {
            let own = self.panes.moved.get(*node);
            own.is_some_and(|own| self.is_inside(own, index))
        };
        let leaving = self.exiting_nodes().filter(is_in_it);
        let extents = std::iter::once(carried)
            .chain(leaving)
            .filter_map(|node| self.reach_of_all_in(node));
        let frame = self.nodes.frames[carried];
        extents.fold(frame, Rect::union)
    }

    // Where the layout has it, and as far from there as what is moved in it goes.
    fn reach_of_all_in(&self, root: usize) -> Option<Rect> {
        let extent = self.extent_of_all_in(root, &mut Vec::new());
        let own = self.panes.moved.get(root);
        if !own.is_some_and(|own| self.panes[own].holds_panes) {
            return extent;
        }
        let (mut reach, mut pending) = (extent, vec![root]);
        while let Some(node) = pending.pop() {
            let inner = self.panes.moved.get(node).filter(|_| node != root);
            let [across, down] = inner.map_or([0.0; 2], |inner| self.panes[inner].strides);
            if [across, down] == [0.0, 0.0] {
                let inside = self.panes.of_node.get(node);
                if inside.is_none_or(|pane| self.panes[pane].node.is_none()) {
                    pending.extend(self.nodes.tree.children(node));
                }
                continue;
            }
            let farthest = self.reach_of_all_in(node).map(|area| {
                let area = stretched(area, Axis::Horizontal, across, across);
                stretched(area, Axis::Vertical, down, down)
            });
            reach = reach.into_iter().chain(farthest).reduce(Rect::union);
        }
        reach
    }

    // What is turned around a pane has the farthest that the content of that goes in its spread.
    pub(super) fn forget_spreads_around(&mut self, pane: usize) {
        let mut around = self.panes[pane].parent;
        while around != 0 {
            if self.panes[around].spread.take().is_some() {
                self.panes.marks.mark_now(around, Marks::ASKED);
                self.panes.marks.ask(around);
            }
            around = self.panes[around].parent;
        }
    }

    pub(super) fn update_culling(&mut self, scene: &mut Scene, scale: f32) {
        for glide in &self.motions.glides {
            self.panes.marks.mark_now(glide.pane, Marks::ASKED);
        }
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            let pane = &self.panes[index];
            let is_redrawn = |pane: usize| self.panes.marks.now(pane).has(Marks::REDRAWN);
            let is_asked = |pane: usize| self.panes.marks.now(pane).has(Marks::ASKED);
            let is_due = || self.look.is_due || is_asked(index) || is_redrawn(pane.parent);
            if !(pane.culls && is_due()) {
                continue;
            }
            let turn = pane.transform_values.filter(|_| pane.spread.is_none());
            if let Some((mut turn, turned)) = turn.zip(pane.carried) {
                let mut by = pane.moved_by(Some(self.nodes.frames[turned]));
                if self.is_pane_mirrored(index) {
                    (turn, by[0]) = (turn.mirrored(), -by[0]);
                }
                let (spread, frame) = (
                    self.extent_in_pane(index, turned),
                    self.nodes.frames[turned],
                );
                let pane = &mut self.panes[index];
                pane.spread = Some(spread);
                pane.follow_turn(turn, frame, by);
            }
            if let Some(area) = self.cull_rect(index) {
                self.panes[index].drawn_area = Some(area);
                self.panes.marks.mark_now(index, Marks::REDRAWN);
                if !self.panes[index].culled_items.is_empty() {
                    self.recull(scene, index, scale);
                }
            }
        }
        self.panes.marks.end();
        let mut unculled = std::mem::take(&mut self.pending.unculled);
        for item in unculled.drain(..) {
            self.cull_item(scene, item, scale);
        }
        self.pending.unculled = unculled;
    }

    fn recull(&mut self, scene: &mut Scene, index: usize, scale: f32) {
        self.drop_removed_items(index);
        let items = std::mem::take(&mut self.panes[index].culled_items);
        let pane = &self.panes[index];
        let is_near = |item: &&PackedItem| self.is_near(pane, (**item).into());
        let (near, far): (Vec<PackedItem>, Vec<PackedItem>) = items.iter().partition(is_near);
        for item in far.into_iter().chain(near) {
            self.cull_item(scene, item.into(), scale);
        }
        self.panes[index].culled_items = items;
    }

    fn is_near(&self, pane: &Pane, item: CulledItem) -> bool {
        let area = pane.drawn_area.unwrap_or_default();
        match item {
            CulledItem::Text(label) => overlap(self.labels.spots[label].bounds, area),
            CulledItem::Image(node) => {
                let area = pane.ways().fold(area, |near, way| {
                    let ahead = 2.0 * self.look.along(way.axis);
                    let near_sight = (way.axis.component(area.w, area.h) - ahead).max(0.0);
                    let margin = IMAGE_MARGIN * near_sight;
                    stretched(near, way.axis, margin, margin)
                });
                let reach = self.reach_of_shape(node);
                overlap(widened(self.nodes.frames[node], reach), area)
            }
        }
    }

    pub(super) fn cull_item(&mut self, scene: &mut Scene, item: CulledItem, scale: f32) {
        let Some(pane) = self.pane_with(item) else {
            return;
        };
        let corner = self.panes.corner(pane);
        let pane = &self.panes[pane];
        match item {
            CulledItem::Text(label) => {
                let Spot {
                    is_drawn, origin, ..
                } = self.labels.spots[label];
                if pane.culls && !is_drawn && !self.is_near(pane, item) {
                    return;
                }
                let area = pane.culls.then(|| pane.drawn_area.unwrap_or_default());
                let Some(shown) = &self.labels.all[label] else {
                    return;
                };
                let size = shown.paragraph.style().size;
                let detail = pane
                    .detail
                    .min((MAX_PIXELS_PER_EM / (size * scale)).max(1.0));
                let at = [0, 1].map(|axis| {
                    let from = [origin[axis], corner[axis]].map(|at| (at * scale).round());
                    (from[0] - from[1]) / scale
                });
                self.cull_text(scene, (label, at), area, scale * detail);
                if let Some(grounds) = self.labels.grounds {
                    (grounds.place)(self, scene, label, scale);
                }
            }
            CulledItem::Image(node) => {
                let near = !pane.culls || self.is_near(pane, item);
                let detail = pane.detail;
                self.place_picture(scene, node, near, scale, detail);
            }
        }
    }

    fn cull_text(
        &mut self,
        scene: &mut Scene,
        (label, at): (usize, [f32; 2]),
        area: Option<Rect>,
        scale: f32,
    ) {
        let Some(text) = self.labels.system.as_mut() else {
            return;
        };
        let spot = &mut self.labels.spots[label];
        let label = self.labels.all[label].as_mut().expect("mounted label");
        let Some(LabelPlace { layer, .. }) = spot.place else {
            return;
        };
        if label.width > 0.0 {
            text.set_width(&mut label.paragraph, Some(label.width));
        }
        let rows = label.visible_rows(*spot, area);
        spot.is_drawn = !rows.is_empty();
        let change = label.paragraph.take_change();
        let shape = (label.paragraph.alignment_width(), scale);
        let as_shown = change != Change::All && label.shown_for == Some(shape);
        let stay = if as_shown {
            rows.start.max(label.rows.start)..rows.end.min(label.rows.end)
        } else {
            0..0
        };
        let emitted = &mut self.labels.emitted;
        if rows.is_empty() {
            label.remove_glyphs(&mut scene[layer]);
        } else if stay.is_empty() {
            text.emit(&label.paragraph, rows.clone(), scale, scene, emitted);
            label.show_glyphs(&mut scene[layer], None, emitted, at);
        } else {
            let shown = &mut scene[layer];
            if label.rows != rows {
                label.keep_glyphs(shown, &stay);
            }
            if label.drawn_at != at {
                move_instances(&mut shown.glyphs, &label.glyphs, at);
                move_instances(&mut shown.pictures, &label.pictures, at);
            }
            let changed = match change {
                Change::Rows(rows) => rows.start.max(stay.start)..rows.end.min(stay.end),
                Change::None | Change::All => 0..0,
            };
            for part in [changed, rows.start..stay.start, stay.end..rows.end] {
                if !part.is_empty() {
                    text.emit(&label.paragraph, part.clone(), scale, scene, emitted);
                    label.show_glyphs(&mut scene[layer], Some(&part), emitted, at);
                }
            }
        }
        label.shown_for = (!rows.is_empty()).then_some(shape);
        label.rows = rows;
        label.drawn_at = at;
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Instance<S> {
    pub(super) slot: SlotId<S>,
    offset: [f32; 2],
    pub(super) row: u32,
}

fn masks(emitted: &[EmittedGlyph]) -> impl Iterator<Item = (&EmittedGlyph, GlyphStyle)> {
    emitted.iter().filter_map(|instance| match instance.ink {
        Ink::Mask(style) => Some((instance, style)),
        Ink::Color(_) => None,
    })
}

fn colors(emitted: &[EmittedGlyph]) -> impl Iterator<Item = (&EmittedGlyph, ImageStyle)> {
    emitted.iter().filter_map(|instance| match instance.ink {
        Ink::Mask(_) => None,
        Ink::Color(style) => Some((instance, style)),
    })
}

fn places<S>(instances: &[Instance<S>], rows: &Range<usize>) -> Range<usize> {
    let before = |end: usize| instances.partition_point(|instance| (instance.row as usize) < end);
    before(rows.start)..before(rows.end)
}

fn replace_instances<'a, S: Copy + Default + PartialEq>(
    store: &mut LazyStore<S>,
    instances: &mut Vec<Instance<S>>,
    places: Range<usize>,
    mut emitted: impl Iterator<Item = (&'a EmittedGlyph, S)>,
    [x, y]: [f32; 2],
) {
    let mut next = places.start;
    let place = |rect: Rect| rect.at(x + rect.x, y + rect.y);
    for old in &mut instances[places.clone()] {
        let Some((EmittedGlyph { rect, row, .. }, style)) = emitted.next() else {
            break;
        };
        store.set_rect(old.slot, place(*rect));
        store.set_style(old.slot, style);
        (old.offset, old.row) = ([rect.x, rect.y], *row);
        next += 1;
    }
    if next < places.end {
        for removed in instances.drain(next..places.end) {
            store.remove(removed.slot);
        }
        return;
    }
    let added = emitted.map(|(EmittedGlyph { rect, row, .. }, style)| Instance {
        slot: store.insert(place(*rect), style),
        offset: [rect.x, rect.y],
        row: *row,
    });
    instances.splice(next..next, added);
}

fn retain_rows<S: Copy + Default + PartialEq>(
    store: &mut LazyStore<S>,
    instances: &mut Vec<Instance<S>>,
    rows: &Range<usize>,
) {
    let Range { start, end } = places(instances, rows);
    for removed in instances.drain(end..) {
        store.remove(removed.slot);
    }
    for removed in instances.drain(..start) {
        store.remove(removed.slot);
    }
}

fn move_instances<S: Copy + Default + PartialEq>(
    store: &mut LazyStore<S>,
    instances: &[Instance<S>],
    [x, y]: [f32; 2],
) {
    for instance in instances {
        store.set_position(
            instance.slot,
            x + instance.offset[0],
            y + instance.offset[1],
        );
    }
}
