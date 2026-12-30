//! How a row leaves the hand: it goes to its place in the list, and is seen there again.

use std::cell::Cell;
use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::Signal;

use super::{Carrier, Held, LAND};
use crate::animation::spring_then;
use crate::host::coordinates::window_frame;
use crate::host::row_places::{axis_of, finish_moving, keep_mounted, row_of, start_of_row};

impl Carrier {
    pub(super) fn land(&self, held: &Held, speed: Option<[f32; 2]>) {
        let list = self.list(held.list);
        let Some((to, list)) = self.place_to_land(held).zip(list) else {
            return;
        };
        let left = Rc::new(Cell::new(3));
        let [across, down] = [0, 1].map(|side| speed.map(|speed| speed[side]));
        let ways = [
            (self.at[0], to[0], across),
            (self.at[1], to[1], down),
            (self.rise, 0.0, None),
        ];
        for (signal, to, speed) in ways {
            let (left, list, held) = (Rc::clone(&left), Rc::clone(&list), self.held);
            spring_then(signal, to, speed, LAND, move || {
                left.set(left.get() - 1);
                if left.get() > 0 {
                    return;
                }
                let index = held.get_untracked().map(|held| held.index);
                if let Some(row) = index.and_then(|index| row_of(list.element, index)) {
                    finish_moving(row);
                }
                keep_mounted(list.element, None);
                held.set(None);
            });
        }
    }

    fn place_to_land(&self, held: &Held) -> Option<[f32; 2]> {
        let spot = held.spot()?;
        let element = self.list(spot.list)?.element;
        let start = start_of_row(element, spot.index)?;
        let row = row_of(element, held.index).and_then(window_frame);
        let row = row.filter(|row| row.w > 0.0).or_else(|| element.frame())?;
        Some(match axis_of(element)? {
            Axis::Horizontal => [start, row.y],
            Axis::Vertical => [row.x, start],
        })
    }

    pub(super) fn put_down(&self) {
        self.free_row(self.held.get_untracked());
        self.is_in_hand.set(false);
        self.held.set(None);
    }

    pub(super) fn free_row(&self, held: Option<Held>) {
        if let Some(list) = held.and_then(|held| self.list(held.list)) {
            keep_mounted(list.element, None);
        }
    }

    pub(crate) fn lose(&self, index: Signal<usize>) {
        let is_held = self.held.is_alive() && self.is_away(index);
        if !is_held {
            return;
        }
        if let Some(content) = self.content.take() {
            content.freeze(&[]);
        }
        self.put_down();
    }
}
