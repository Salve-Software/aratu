//! Short ways to change what signals often hold: a list, or whether something is so.

use crate::Signal;

impl Signal<bool> {
    /// Turns `true` into `false` and back, in a signal of a `bool`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn toggle(self) {
        self.update(|value| *value = !*value);
    }
}

impl<T: 'static> Signal<Vec<T>> {
    /// Adds an item at the end, in a signal of a `Vec`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn push(self, item: T) {
        self.update(|items| items.push(item));
    }

    /// Keeps only the items for which `stays` returns true, in a signal of a `Vec`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn retain(self, stays: impl FnMut(&T) -> bool) {
        self.maybe_update(|items| {
            let before = items.len();
            items.retain(stays);
            items.len() != before
        });
    }

    /// Puts an item at another index, in a signal of a `Vec`, as a `reorderable` list asks for.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn move_item(self, from: usize, to: usize) {
        self.update(|items| {
            let item = items.remove(from);
            items.insert(to, item);
        });
    }
}
