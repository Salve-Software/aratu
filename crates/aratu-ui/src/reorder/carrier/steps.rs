//! What moves a row without a finger, for who uses a screen reader.

use aratu_reactive::{Signal, batch};

use super::{Carrier, ListOfRows, Spot};
use crate::host::row_places::row_count;

impl Carrier {
    pub(crate) fn step(&self, list: &ListOfRows, index: Signal<usize>, is_forward: bool) {
        let from = index.get_untracked();
        let to = if is_forward {
            Some(from + 1).filter(|to| *to < row_count(list.element))
        } else {
            from.checked_sub(1)
        };
        if let Some(to) = to {
            let [from, to] = [from, to].map(|index| Spot {
                list: list.id,
                index,
            });
            batch(|| (self.on_move)(from, to));
        }
    }
}
