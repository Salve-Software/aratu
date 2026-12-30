//! What moves a row without a finger, for who uses a screen reader.

use std::rc::Rc;

use aratu_reactive::{Signal, batch};
use aratu_scene::Rect;

use super::{Carrier, ListOfRows, Spot};
use crate::Element;
use crate::host::row_places::row_count;
use crate::reorder::words::MoveTo;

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

    pub(super) fn offer_lists(
        self: &Rc<Self>,
        row: Element,
        list: &Rc<ListOfRows>,
        index: Signal<usize>,
    ) -> Element {
        let aside = [(MoveTo::ListBefore, false), (MoveTo::ListAfter, true)];
        aside.into_iter().fold(row, |row, (name, is_forward)| {
            let (carrier, list) = (Rc::clone(self), Rc::clone(list));
            let step = move || carrier.step_aside(&list, index, is_forward);
            row.accessibility_action(move || name.text(), step)
        })
    }

    // Into the list before or after this one, as they are read.
    fn step_aside(&self, own: &ListOfRows, index: Signal<usize>, is_forward: bool) {
        let lists = self.lists.borrow().clone();
        let place = |(at, list): (usize, &Rc<ListOfRows>)| {
            let Rect { x, y, .. } = list.element.frame()?;
            Some((x + y, at))
        };
        let places = || lists.iter().enumerate().filter_map(place);
        let at = lists.iter().position(|list| list.id == own.id);
        let own_place = at.and_then(|at| place((at, &lists[at])));
        let Some(here) = own_place else {
            return;
        };
        let nearer = |one: &(f32, usize), other: &(f32, usize)| {
            one.0.total_cmp(&other.0).then(one.1.cmp(&other.1))
        };
        let beside = if is_forward {
            places().filter(|there| *there > here).min_by(nearer)
        } else {
            places().filter(|there| *there < here).max_by(nearer)
        };
        if let Some((_, at)) = beside {
            let list = &lists[at];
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
