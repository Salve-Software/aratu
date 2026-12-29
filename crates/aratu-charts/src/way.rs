//! How far values are on their way from where they were.

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{
    Curve, Signal, animate, comes_by_scrolling, is_of_another_item, signal, stop_animation,
};

// Each change of the values has a number, from one. What has not changed yet, or does not move, has none.
#[derive(Clone)]
pub(crate) struct Way {
    part: Signal<f32>,
    number: Rc<Cell<usize>>,
    is_there_at_first: bool,
}

impl Way {
    pub(crate) fn new() -> Self {
        Self {
            part: signal(1.0),
            number: Rc::default(),
            is_there_at_first: comes_by_scrolling(),
        }
    }

    pub(crate) fn part_of(&self, number: Option<usize>) -> f64 {
        match number {
            None => 1.0,
            Some(number) if number == self.number.get() => self.part.get().into(),
            Some(_) => 0.0,
        }
    }

    pub(crate) fn begin(&self, number: Option<usize>, pace: (f32, Curve)) {
        let Some(number) = number else {
            return;
        };
        let last = self.number.replace(number);
        if last == number {
            return;
        }
        if is_of_another_item(self.part) || last == 0 && self.is_there_at_first {
            stop_animation(self.part);
            self.part.set(1.0);
        } else {
            self.part.set(0.0);
            animate(self.part, 1.0, pace);
        }
    }
}
