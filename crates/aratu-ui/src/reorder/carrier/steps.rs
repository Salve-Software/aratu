//! What moves a row without a finger, for who uses a screen reader.

use aratu_reactive::{Signal, batch};
use aratu_scene::Rect;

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

    // Into the list before or after this one, as they are read.
    pub(crate) fn step_aside(&self, own: &ListOfRows, index: Signal<usize>, is_forward: bool) {
        let lists = self.lists.borrow().clone();
        let places = lists.iter().filter_map(|list| {
            let Rect { x, y, .. } = list.element.frame()?;
            Some((x + y, list))
        });
        let mut places: Vec<_> = places.collect();
        places.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        let at = places.iter().position(|(_, list)| list.id == own.id);
        let beside = at.and_then(|at| {
            if is_forward {
                places.get(at + 1)
            } else {
                places.get(at.checked_sub(1)?)
            }
        });
        if let Some((_, list)) = beside {
            let from = Spot {
                list: own.id,
                index: index.get_untracked(),
            };
            let to = Spot {
                list: list.id,
                index: from.index.min(row_count(list.element)),
            };
            batch(|| (self.on_move)(from, to));
        }
    }
}
