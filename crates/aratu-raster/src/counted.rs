//! How many pixels at round corners are worked out one by one, which is what drawing them costs.

use std::cell::Cell;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn add_one() {
    COUNT.set(COUNT.get() + 1);
}

pub(crate) fn pixels_worked_out(draw: impl FnOnce()) -> usize {
    COUNT.set(0);
    draw();
    COUNT.get()
}
