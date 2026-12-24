use std::ops::Deref;

use crate::{Rect, SlotId, SlotRun, Store};

/// A store that takes no memory until something is inserted, as most of a layer's never are.
pub struct LazyStore<S: 'static>(Option<Box<Store<S>>>);

impl<S: 'static> Default for LazyStore<S> {
    fn default() -> Self {
        Self(None)
    }
}

impl<S: 'static> Deref for LazyStore<S> {
    type Target = Store<S>;

    fn deref(&self) -> &Store<S> {
        self.0.as_deref().unwrap_or(Store::EMPTY)
    }
}

impl<S: Copy + Default + PartialEq + 'static> LazyStore<S> {
    /// Returns the bytes allocated.
    pub fn bytes(&self) -> usize {
        let store = self.0.as_deref();
        store.map_or(0, |store| size_of_val(store) + store.bytes())
    }

    pub fn insert(&mut self, rect: Rect, style: S) -> SlotId<S> {
        self.0.get_or_insert_default().insert(rect, style)
    }

    /// Adds an item that is painted over another.
    pub fn insert_over(&mut self, under: SlotId<S>, rect: Rect, style: S) -> SlotId<S> {
        self.0
            .get_or_insert_default()
            .insert_over(under, rect, style)
    }

    pub fn remove(&mut self, id: SlotId<S>) -> Option<(Rect, S)> {
        self.as_mut()?.remove(id)
    }

    pub fn set_rect(&mut self, id: SlotId<S>, rect: Rect) -> bool {
        self.as_mut().is_some_and(|store| store.set_rect(id, rect))
    }

    pub fn set_position(&mut self, id: SlotId<S>, x: f32, y: f32) -> bool {
        self.as_mut()
            .is_some_and(|store| store.set_position(id, x, y))
    }

    pub fn set_style(&mut self, id: SlotId<S>, style: S) -> bool {
        self.as_mut()
            .is_some_and(|store| store.set_style(id, style))
    }

    /// Marks a slot as changed when what its style refers to is.
    pub fn touch(&mut self, id: SlotId<S>) {
        self.change(|store| store.touch(id));
    }

    /// Returns how many changes happened since the last call.
    pub fn take_changes(&mut self) -> u32 {
        self.as_mut().map_or(0, Store::take_changes)
    }

    pub fn invalidate(&mut self) {
        self.change(Store::invalidate);
    }

    /// Marks everything clean without giving it to anyone.
    pub fn forget_changes(&mut self) {
        self.change(Store::forget_changes);
    }

    pub fn flush_rects(&mut self, upload: impl FnMut(usize, &[Rect])) {
        self.change(|store| store.flush_rects(upload));
    }

    pub fn flush_styles(&mut self, upload: impl FnMut(usize, &[S])) {
        self.change(|store| store.flush_styles(upload));
    }

    /// Visits the runs of slots that changed and marks them clean.
    pub fn flush(&mut self, take: impl FnMut(SlotRun, &[Rect], &[S])) {
        self.change(|store| store.flush(take));
    }

    /// Marks a run dirty again, for when what `flush` gave could not be uploaded.
    pub fn restore_dirty(&mut self, run: &SlotRun) {
        self.change(|store| store.restore_dirty(run));
    }

    pub(crate) fn as_mut(&mut self) -> Option<&mut Store<S>> {
        self.0.as_deref_mut()
    }

    fn change(&mut self, change: impl FnOnce(&mut Store<S>)) {
        if let Some(store) = self.as_mut() {
            change(store);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{QuadStyle, Rgba};

    #[test]
    fn a_store_takes_no_memory_until_something_is_in_it() {
        let mut full = LazyStore::default();
        let id = full.insert(Rect::default(), QuadStyle::fill(Rgba::BLACK));
        assert!(full.bytes() > size_of::<Store<QuadStyle>>());

        let mut store = LazyStore::<QuadStyle>::default();
        assert!(store.is_empty() && !store.is_dirty() && store.rects().is_empty());
        store.flush(|_, _, _| panic!("there is nothing in it"));
        store.invalidate();
        store.touch(id);
        assert_eq!(store.remove(id), None);
        assert!(!store.set_rect(id, Rect::default()));
        assert_eq!((store.take_changes(), store.bytes()), (0, 0));
    }
}
