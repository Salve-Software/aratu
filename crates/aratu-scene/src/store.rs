//! Instances in columns, a slot for each, that know what of them changed.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::marker::PhantomData;

use crate::{DirtyPages, GlyphStyle, ImageStyle, PAGE_SLOTS, QuadStyle, Rect, SlotRun};

/// Stops resolving when the item is removed, even if the slot is reused.
pub struct SlotId<S> {
    pub(crate) slot: u32,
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
    pub(crate) rects: Vec<Rect>,
    pub(crate) styles: Vec<S>,
    generations: Vec<u32>,
    free: BinaryHeap<Reverse<u32>>,
    live: usize,
    dirty_rects: DirtyPages,
    pub(crate) dirty_styles: DirtyPages,
    pub(crate) changes: u32,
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{PictureRun, Rgba};

    const RED: QuadStyle = QuadStyle::fill(Rgba::rgb(255, 0, 0));

    pub(crate) fn flushed_rect_runs(store: &mut Store<QuadStyle>) -> Vec<(usize, usize)> {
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
}
