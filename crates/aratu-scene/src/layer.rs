use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::marker::PhantomData;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};

use crate::atlas::Moves;
use crate::quad::Round;
use crate::{
    Corners, DirtyPages, PAGE_SLOTS, Placement, QuadStyle, Rgba, SlotRun, Track, Transform,
};

/// Position and size in logical pixels, relative to the layer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn at(self, x: f32, y: f32) -> Self {
        Self { x, y, ..self }
    }
}

/// Where a glyph comes from in the atlas (in texels) and what color it is painted with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GlyphStyle {
    pub atlas: [u16; 4],
    pub color: Rgba,
    pub page: u32,
}

impl GlyphStyle {
    pub const fn new(x: u16, y: u16, w: u16, h: u16, color: Rgba) -> Self {
        Self {
            atlas: [x, y, w, h],
            color,
            page: 0,
        }
    }
}

/// The image an instance shows by its slot, the part of it in texels, and the corners rounded.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ImageStyle {
    pub source: [u16; 4],
    pub image: u32,
    round: Round,
}

impl ImageStyle {
    pub const fn new(image: u32, source: [u16; 4]) -> Self {
        Self {
            source,
            image,
            round: Round::NONE,
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        Self {
            round: self.round.radius(radius),
            ..self
        }
    }

    /// Rounds only `corners` by the radius, and leaves the others square.
    pub const fn corners(self, corners: Corners) -> Self {
        Self {
            round: self.round.corners(corners),
            ..self
        }
    }

    /// The radius of the corners it rounds, which half of the smaller side limits.
    pub fn corner_radius(&self) -> f32 {
        self.round.corner_radius()
    }

    pub fn rounded(&self) -> Corners {
        self.round.rounded()
    }
}

/// Stops resolving when the item is removed, even if the slot is reused.
pub struct SlotId<S> {
    slot: u32,
    generation: u32,
    marker: PhantomData<fn() -> S>,
}

pub type QuadId = SlotId<QuadStyle>;
pub type GlyphId = SlotId<GlyphStyle>;
pub type PictureId = SlotId<ImageStyle>;

impl<S> Clone for SlotId<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for SlotId<S> {}

impl<S> PartialEq for SlotId<S> {
    fn eq(&self, other: &Self) -> bool {
        (self.slot, self.generation) == (other.slot, other.generation)
    }
}

impl<S> Eq for SlotId<S> {}

impl<S> std::hash::Hash for SlotId<S> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.slot, self.generation).hash(state);
    }
}

impl<S> std::fmt::Debug for SlotId<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SlotId({}v{})", self.slot, self.generation)
    }
}

/// Two columns of instances, rectangle and style, with stable slots and dirty pages.
pub struct Store<S> {
    rects: Vec<Rect>,
    styles: Vec<S>,
    generations: Vec<u32>,
    free: BinaryHeap<Reverse<u32>>,
    live: usize,
    dirty_rects: DirtyPages,
    dirty_styles: DirtyPages,
    changes: u32,
}

impl<S> Default for Store<S> {
    fn default() -> Self {
        Self {
            rects: Vec::new(),
            styles: Vec::new(),
            generations: Vec::new(),
            free: BinaryHeap::new(),
            live: 0,
            dirty_rects: DirtyPages::default(),
            dirty_styles: DirtyPages::default(),
            changes: 0,
        }
    }
}

impl<S: Copy + Default + PartialEq> Store<S> {
    pub fn insert(&mut self, rect: Rect, style: S) -> SlotId<S> {
        let slot = match self.free.pop() {
            Some(Reverse(slot)) => {
                self.rects[slot as usize] = rect;
                self.styles[slot as usize] = style;
                slot
            }
            None => {
                self.rects.push(rect);
                self.styles.push(style);
                self.generations.push(0);
                self.rects.len() as u32 - 1
            }
        };
        self.dirty_rects.mark(slot as usize);
        self.dirty_styles.mark(slot as usize);
        self.changes = self.changes.saturating_add(1);
        self.live += 1;
        self.id(slot as usize)
    }

    pub fn remove(&mut self, id: SlotId<S>) -> Option<(Rect, S)> {
        let slot = self.slot(id)?;
        let removed = (self.rects[slot], self.styles[slot]);
        self.rects[slot] = Rect::default();
        self.styles[slot] = S::default();
        self.generations[slot] = self.generations[slot].wrapping_add(1);
        self.free.push(Reverse(slot as u32));
        self.dirty_rects.mark(slot);
        self.changes = self.changes.saturating_add(1);
        self.live -= 1;
        Some(removed)
    }

    pub fn contains(&self, id: SlotId<S>) -> bool {
        self.slot(id).is_some()
    }

    pub fn rect(&self, id: SlotId<S>) -> Option<Rect> {
        self.slot(id).map(|slot| self.rects[slot])
    }

    pub fn style(&self, id: SlotId<S>) -> Option<S> {
        self.slot(id).map(|slot| self.styles[slot])
    }

    pub fn set_rect(&mut self, id: SlotId<S>, rect: Rect) -> bool {
        let Some(slot) = self.slot(id) else {
            return false;
        };
        if self.rects[slot] != rect {
            self.rects[slot] = rect;
            self.dirty_rects.mark(slot);
            self.changes = self.changes.saturating_add(1);
        }
        true
    }

    pub fn set_position(&mut self, id: SlotId<S>, x: f32, y: f32) -> bool {
        match self.rect(id) {
            Some(rect) => self.set_rect(id, rect.at(x, y)),
            None => false,
        }
    }

    pub fn set_style(&mut self, id: SlotId<S>, style: S) -> bool {
        let Some(slot) = self.slot(id) else {
            return false;
        };
        if self.styles[slot] != style {
            self.styles[slot] = style;
            self.dirty_styles.mark(slot);
            self.changes = self.changes.saturating_add(1);
        }
        true
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Every slot's rectangle, a free slot's empty, in paint order.
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    pub fn styles(&self) -> &[S] {
        &self.styles
    }

    /// Length of the columns counting free slots: it is the instance count of the draw call.
    pub fn slots(&self) -> usize {
        self.rects.len()
    }

    /// Bytes it holds on to, for slots in use or vacant.
    pub fn bytes(&self) -> usize {
        self.rects.capacity() * size_of::<Rect>()
            + self.styles.capacity() * size_of::<S>()
            + self.generations.capacity() * size_of::<u32>()
            + self.free.capacity() * size_of::<u32>()
            + self.dirty_rects.bytes()
            + self.dirty_styles.bytes()
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty_rects.is_empty() || !self.dirty_styles.is_empty()
    }

    /// The pages with a change in either column since they were flushed, in order.
    pub fn dirty_pages(&self) -> impl Iterator<Item = usize> + '_ {
        self.dirty_rects.union(&self.dirty_styles)
    }

    /// How many insertions, removals and rectangle or style changes happened since the last call.
    pub fn take_changes(&mut self) -> u32 {
        std::mem::take(&mut self.changes)
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<SlotId<S>> {
        let slot = self.rects.iter().rposition(|rect| rect.contains(x, y))?;
        Some(self.id(slot))
    }

    pub fn invalidate(&mut self) {
        self.dirty_rects.mark_all(self.rects.len());
        self.dirty_styles.mark_all(self.styles.len());
    }

    pub fn flush_rects(&mut self, mut upload: impl FnMut(usize, &[Rect])) {
        let rects = &self.rects;
        self.dirty_rects
            .drain(rects.len(), |run| upload(run.start, &rects[run]));
    }

    pub fn flush_styles(&mut self, mut upload: impl FnMut(usize, &[S])) {
        let styles = &self.styles;
        self.dirty_styles
            .drain(styles.len(), |run| upload(run.start, &styles[run]));
    }

    /// Hands over both columns at the runs of slots that changed, and leaves them clean.
    pub fn flush(&mut self, mut take: impl FnMut(SlotRun, &[Rect], &[S])) {
        let (rects, styles) = (&self.rects, &self.styles);
        let (moved, restyled) = (&mut self.dirty_rects, &mut self.dirty_styles);
        DirtyPages::drain_both(moved, restyled, rects.len(), |run| {
            let slots = run.slots.clone();
            take(run, &rects[slots.clone()], &styles[slots]);
        });
    }

    /// Takes a run as changed once more, when what `flush` handed over went nowhere.
    pub fn unflush(&mut self, run: &SlotRun) {
        for slot in run.slots.clone().step_by(PAGE_SLOTS) {
            if run.rects {
                self.dirty_rects.mark(slot);
            }
            if run.styles {
                self.dirty_styles.mark(slot);
            }
        }
    }

    fn id(&self, slot: usize) -> SlotId<S> {
        SlotId {
            slot: slot as u32,
            generation: self.generations[slot],
            marker: PhantomData,
        }
    }

    pub(crate) fn slot(&self, id: SlotId<S>) -> Option<usize> {
        let slot = id.slot as usize;
        (self.generations.get(slot) == Some(&id.generation)).then_some(slot)
    }
}

/// Consecutive picture slots that show the same image: what one draw call can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureRun {
    pub first: usize,
    pub count: usize,
    pub image: u32,
}

impl Store<QuadStyle> {
    /// The topmost quad at a point, through the shadows, which nothing is hit by, when each is as
    /// much larger than it is as `stretch` says.
    pub fn box_at(&self, x: f32, y: f32, stretch: [f32; 2]) -> Option<QuadId> {
        let [wider, taller] = stretch;
        let slot = (self.rects.iter().zip(&self.styles)).rposition(|(rect, style)| {
            let (w, h) = (rect.w + wider, rect.h + taller);
            Rect { w, h, ..*rect }.contains(x, y) && !style.is_shadow()
        })?;
        Some(self.id(slot))
    }
}

impl Store<GlyphStyle> {
    /// The atlas region of every glyph, as many times as it is drawn.
    pub(crate) fn regions(&self) -> impl Iterator<Item = [u16; 4]> {
        let regions = self.styles.iter().map(|style| style.atlas);
        regions.filter(|[_, _, width, _]| *width > 0)
    }

    /// Takes the glyphs to where the atlas moved their regions.
    pub(crate) fn follow(&mut self, moves: &Moves) {
        for (slot, style) in self.styles.iter_mut().enumerate() {
            if let Some(moved) = moves.get(style.atlas)
                && moved != style.atlas
            {
                style.atlas = moved;
                self.dirty_styles.mark(slot);
                self.changes = self.changes.saturating_add(1);
            }
        }
    }
}

impl Store<ImageStyle> {
    /// The runs of pictures in slot order, leaving out free and empty slots.
    pub fn runs(&self, runs: &mut Vec<PictureRun>) {
        runs.clear();
        for (slot, (rect, style)) in self.rects.iter().zip(&self.styles).enumerate() {
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.image == style.image => run.count = slot + 1 - run.first,
                _ => runs.push(PictureRun {
                    first: slot,
                    count: 1,
                    image: style.image,
                }),
            }
        }
    }
}

/// What another shows in a layer, over all that is the layer's own: by its number, in the box of a
/// slot, as large and as round as that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guest {
    pub number: u32,
    pub slot: u32,
    pub rect: Rect,
    pub style: QuadStyle,
}

/// What one offset moves together: quads paint first, then images, then glyphs, in slot order.
pub struct Layer {
    pub quads: Store<QuadStyle>,
    pub pictures: Store<ImageStyle>,
    pub glyphs: Store<GlyphStyle>,
    placement: Placement,
    track: Option<Track>,
    guest: Option<(u32, QuadId)>,
    dirty_offset: bool,
    dirty_clip: bool,
    dirty_track: bool,
    dirty_guest: bool,
    hit_testable: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            quads: Store::default(),
            pictures: Store::default(),
            glyphs: Store::default(),
            placement: Placement::default(),
            track: None,
            guest: None,
            dirty_offset: false,
            dirty_clip: false,
            dirty_track: false,
            dirty_guest: false,
            hit_testable: true,
        }
    }
}

impl Layer {
    /// Bytes its quads, pictures and glyphs hold on to.
    pub fn bytes(&self) -> usize {
        self.quads.bytes() + self.pictures.bytes() + self.glyphs.bytes()
    }

    /// Decorative layers can pass pointer input through to the content below.
    pub fn set_hit_testable(&mut self, enabled: bool) {
        self.hit_testable = enabled;
    }

    pub fn hit_testable(&self) -> bool {
        self.hit_testable
    }

    /// Who shows something of its own in the layer.
    pub fn guest(&self) -> Option<Guest> {
        let (number, place) = self.guest?;
        let slot = self.quads.slot(place)?;
        Some(Guest {
            number,
            slot: place.slot,
            rect: self.quads.rects[slot],
            style: self.quads.styles[slot],
        })
    }

    /// Has something of another's, known by a number, show where a box of the layer is.
    pub fn set_guest(&mut self, guest: Option<(u32, QuadId)>) {
        if self.guest != guest {
            self.guest = guest;
            self.dirty_guest = true;
        }
    }

    /// Where the layer is, or where it ends up when it follows a track.
    pub fn placement(&self) -> Placement {
        self.placement
    }

    /// Puts the layer somewhere, off any track it followed.
    pub fn place(&mut self, placement: Placement) {
        self.set_offset(placement.offset);
        self.set_stretch(placement.stretch);
        self.set_transform(placement.transform);
        self.set_opacity(placement.opacity);
        self.set_clip(placement.clip);
        self.dirty_track |= self.track.take().is_some();
    }

    /// Where the layer is drawn at an instant.
    pub fn placement_at(&self, now: Instant) -> Placement {
        match &self.track {
            Some(track) if now < track.end() => track.at(now),
            _ => self.placement,
        }
    }

    /// Every place the layer has from an instant on, until it is told otherwise.
    pub(crate) fn places_from(&self, now: Instant) -> &[Placement] {
        match &self.track {
            Some(track) if now < track.end() => track.places_from(now),
            _ => std::slice::from_ref(&self.placement),
        }
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    /// Sends the layer along a track, to stay at its end.
    pub(crate) fn follow(&mut self, track: Track) {
        self.place(track.last());
        self.track = Some(track);
        self.dirty_track = true;
    }

    pub fn offset(&self) -> [f32; 2] {
        self.placement.offset
    }

    pub fn set_offset(&mut self, offset: [f32; 2]) {
        if self.placement.offset != offset {
            self.placement.offset = offset;
            self.dirty_offset = true;
        }
    }

    pub fn stretch(&self) -> [f32; 2] {
        self.placement.stretch
    }

    /// Has its boxes and pictures be wider and taller by so much; it goes with the offset.
    pub fn set_stretch(&mut self, stretch: [f32; 2]) {
        if self.placement.stretch != stretch {
            self.placement.stretch = stretch;
            self.dirty_offset = true;
        }
    }

    pub fn transform(&self) -> Transform {
        self.placement.transform
    }

    /// Scales and turns the layer after its offset; it travels with the offset to a backend.
    pub fn set_transform(&mut self, transform: Transform) {
        if self.placement.transform != transform {
            self.placement.transform = transform;
            self.dirty_offset = true;
        }
    }

    pub fn opacity(&self) -> f32 {
        self.placement.opacity
    }

    /// How much of the layer shows, from 0 to 1; it travels to a backend with the offset.
    pub fn set_opacity(&mut self, opacity: f32) {
        if self.placement.opacity != opacity {
            self.placement.opacity = opacity;
            self.dirty_offset = true;
        }
    }

    /// The part of the view the layer may paint, which its offset does not move.
    pub fn clip(&self) -> Option<Rect> {
        self.placement.clip
    }

    pub fn set_clip(&mut self, clip: Option<Rect>) {
        if self.placement.clip != clip {
            self.placement.clip = clip;
            self.dirty_clip = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty_offset
            || self.dirty_clip
            || self.dirty_track
            || self.dirty_guest
            || self.quads.is_dirty()
            || self.pictures.is_dirty()
            || self.glyphs.is_dirty()
    }

    pub fn invalidate(&mut self) {
        self.quads.invalidate();
        self.pictures.invalidate();
        self.glyphs.invalidate();
        self.dirty_offset = true;
        self.dirty_clip = true;
        self.dirty_track = true;
        self.dirty_guest = true;
    }

    /// The offset, opacity or transform changed since a backend last took the change.
    pub fn offset_changed(&self) -> bool {
        self.dirty_offset
    }

    pub fn take_offset_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_offset)
    }

    pub fn take_clip_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_clip)
    }

    /// Whether another came to show something in the layer, or left it, since the last call.
    pub fn take_guest_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_guest)
    }

    /// Whether the layer was put on a track, or off one, since the last call.
    pub fn take_track_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_track)
    }

    /// Where a layer on a track is now, for a backend that draws each frame; at its end, for good.
    pub fn advance(&mut self, now: Instant) -> Option<Placement> {
        self.dirty_track = false;
        let track = self.track.as_ref()?;
        if now < track.end() {
            return Some(track.at(now));
        }
        self.track = None;
        Some(self.placement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: QuadStyle = QuadStyle::fill(Rgba::rgb(255, 0, 0));

    fn flushed_rect_runs(store: &mut Store<QuadStyle>) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        store.flush_rects(|first, data| runs.push((first, data.len())));
        runs
    }

    #[test]
    fn removed_items_stop_resolving_even_after_their_slot_is_reused() {
        let mut store = Store::default();
        let a = store.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        let b = store.insert(Rect::new(1.0, 0.0, 1.0, 1.0), RED);

        assert_eq!(store.remove(a), Some((Rect::new(0.0, 0.0, 1.0, 1.0), RED)));
        assert!(!store.contains(a));
        assert_eq!(store.remove(a), None);
        assert_eq!(store.len(), 1);

        let c = store.insert(Rect::new(2.0, 0.0, 1.0, 1.0), RED);
        assert_eq!(store.slots(), 2, "the freed slot is reused");
        assert!(!store.contains(a));
        assert!(!store.set_position(a, 9.0, 9.0));
        assert_eq!(store.rect(c), Some(Rect::new(2.0, 0.0, 1.0, 1.0)));
        assert_eq!(store.rect(b), Some(Rect::new(1.0, 0.0, 1.0, 1.0)));
    }

    #[test]
    fn changes_are_counted_once_each_and_only_when_something_changed() {
        let mut store = Store::default();
        let a = store.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        let b = store.insert(Rect::new(2.0, 0.0, 1.0, 1.0), RED);
        assert_eq!(store.take_changes(), 2);

        store.set_position(a, 5.0, 5.0);
        store.set_position(a, 5.0, 5.0);
        store.set_style(b, RED);
        store.remove(b);
        assert_eq!(store.take_changes(), 2, "one move and one removal");

        store.invalidate();
        assert_eq!(
            store.take_changes(),
            0,
            "asking for a resend changes nothing"
        );
    }

    #[test]
    fn the_lowest_free_slot_is_reused_first() {
        let mut store = Store::default();
        let ids: Vec<_> = (0..4)
            .map(|i| store.insert(Rect::new(i as f32, 0.0, 1.0, 1.0), RED))
            .collect();
        store.remove(ids[1]);
        store.remove(ids[2]);

        let back = store.insert(Rect::new(9.0, 0.0, 1.0, 1.0), RED);
        assert_eq!(store.hit_test(9.5, 0.5), Some(back));
        assert_eq!(back.slot, 1);
    }

    #[test]
    fn a_free_slot_is_empty_and_cannot_be_hit() {
        let mut store = Store::default();
        let id = store.insert(Rect::new(0.0, 0.0, 10.0, 10.0), RED);
        store.remove(id);

        assert_eq!(store.hit_test(5.0, 5.0), None);
        let mut rects = Vec::new();
        store.flush_rects(|_, data| rects.extend_from_slice(data));
        assert_eq!(rects, [Rect::default()]);
    }

    #[test]
    fn a_shadow_is_not_hit() {
        let mut store = Store::default();
        let under = store.insert(Rect::new(0.0, 0.0, 10.0, 10.0), RED);
        let shadow = QuadStyle::shadow(Rgba::BLACK, 4.0);
        store.insert(Rect::new(5.0, 5.0, 10.0, 10.0), shadow);
        let as_it_is = [0.0, 0.0];
        assert_eq!(store.box_at(7.0, 7.0, as_it_is), Some(under));
        assert_eq!(store.box_at(12.0, 12.0, as_it_is), None);
        assert_eq!(store.box_at(12.0, 12.0, [3.0, 3.0]), Some(under));
        assert_eq!(store.box_at(7.0, 7.0, [0.0, -4.0]), None);
    }

    #[test]
    fn an_item_with_an_empty_rect_is_still_an_item() {
        let mut store = Store::default();
        let id = store.insert(Rect::default(), RED);
        assert!(store.contains(id));
        assert!(store.set_rect(id, Rect::new(0.0, 0.0, 4.0, 4.0)));
    }

    #[test]
    fn a_change_dirties_only_its_own_page_of_its_own_column() {
        let mut store = Store::default();
        let ids: Vec<_> = (0..1_000)
            .map(|i| store.insert(Rect::new(i as f32, 0.0, 1.0, 1.0), RED))
            .collect();
        assert_eq!(flushed_rect_runs(&mut store), [(0, 1_000)]);
        store.flush_styles(|_, _| {});

        store.set_position(ids[500], 0.0, 7.0);
        assert_eq!(flushed_rect_runs(&mut store), [(448, PAGE_SLOTS)]);

        let mut style_runs = 0;
        store.flush_styles(|_, _| style_runs += 1);
        assert_eq!(style_runs, 0, "moving an item leaves its style alone");

        store.set_style(ids[999], RED.radius(3.0));
        assert_eq!(flushed_rect_runs(&mut store), []);
        let mut runs = Vec::new();
        store.flush_styles(|first, data| runs.push((first, data.len())));
        assert_eq!(runs, [(960, 40)]);
    }

    #[test]
    fn what_was_flushed_to_no_use_is_flushed_again_with_the_rest() {
        let mut store = Store::default();
        let ids: Vec<_> = (0..1_000)
            .map(|i| store.insert(Rect::new(i as f32, 0.0, 1.0, 1.0), RED))
            .collect();
        store.flush(|_, _, _| {});
        store.set_position(ids[70], 5.0, 5.0);
        let mut lost = Vec::new();
        store.flush(|run, _, _| lost.push(run));
        store.set_style(ids[999], RED.radius(3.0));

        lost.iter().for_each(|run| store.unflush(run));
        let mut runs = Vec::new();
        store.flush(|run, rects, styles| {
            assert_eq!(
                (rects.len(), styles.len()),
                (run.slots.len(), run.slots.len())
            );
            runs.push((run.slots, run.rects, run.styles, rects[0].x));
        });

        assert_eq!(
            runs,
            [
                (64..128, true, false, 64.0),
                (960..1_000, false, true, 960.0)
            ]
        );
        assert!(!store.is_dirty());
    }

    #[test]
    fn moving_the_layer_changes_no_instance_data() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(&mut layer.quads);
        layer.quads.flush_styles(|_, _| {});
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(layer.is_dirty());
        assert_eq!(flushed_rect_runs(&mut layer.quads), []);
        assert!(
            layer.offset_changed(),
            "reading leaves the change for the backend"
        );
        assert!(layer.take_offset_change());
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(!layer.is_dirty());
    }

    #[test]
    fn a_guest_is_where_its_box_is_until_the_box_goes() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 50.0, 50.0), RED);
        let clear = QuadStyle::default().radius(6.0);
        let place = layer.quads.insert(Rect::new(5.0, 5.0, 20.0, 10.0), clear);
        layer.set_guest(Some((7, place)));
        assert!(layer.take_guest_change() && !layer.take_guest_change());
        layer.set_guest(Some((7, place)));
        assert!(!layer.take_guest_change(), "it is there already");

        layer.quads.set_position(place, 9.0, 5.0);
        let guest = layer.guest().expect("it is in the layer");
        assert_eq!((guest.number, guest.slot), (7, 1));
        assert_eq!(guest.rect, Rect::new(9.0, 5.0, 20.0, 10.0));
        assert_eq!(guest.style, clear);

        layer.quads.remove(place);
        assert_eq!(layer.guest(), None);
    }

    #[test]
    fn pictures_of_one_image_in_a_row_make_one_run() {
        let mut store = Store::default();
        let style = |image| ImageStyle::new(image, [0, 0, 1, 1]);
        let rect = Rect::new(0.0, 0.0, 1.0, 1.0);
        store.insert(rect, style(3));
        let gap = store.insert(rect, style(3));
        store.insert(rect, style(3));
        store.insert(rect, style(5));
        store.insert(Rect::default(), style(5));
        store.insert(rect, style(3));
        store.remove(gap);

        let mut runs = Vec::new();
        store.runs(&mut runs);

        let run = |first, count, image| PictureRun {
            first,
            count,
            image,
        };
        assert_eq!(runs, [run(0, 3, 3), run(3, 1, 5), run(5, 1, 3)]);
    }

    #[test]
    fn quads_and_glyphs_keep_separate_slots_and_dirty_pages() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(&mut layer.quads);
        layer.quads.flush_styles(|_, _| {});

        let glyph = GlyphStyle::new(0, 0, 8, 8, Rgba::WHITE);
        layer.glyphs.insert(Rect::new(0.0, 0.0, 8.0, 8.0), glyph);

        assert!(!layer.quads.is_dirty());
        assert!(layer.glyphs.is_dirty());
        assert_eq!((layer.quads.slots(), layer.glyphs.slots()), (1, 1));
    }
}
