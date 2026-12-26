use super::{BLUE, GREEN, RED};
use crate::host::testing;
use crate::{Element, Headless, column, row, scroll, signal, text};

fn count(what: fn() -> usize, work: impl FnOnce()) -> usize {
    let before = what();
    work();
    what() - before
}

// Each has a part that may move, and so a layer of its own.
fn rows(name: usize) -> Element {
    let rows = (0..14).map(move |at| {
        let is_on = signal(at % 2 == 0);
        let knob = row().size(10.0, 10.0).background(BLUE);
        let knob = knob.offset(move || [if is_on.get() { 10.0 } else { 0.0 }, 0.0]);
        let row = row().height(30.0).shrink(0.0).background(GREEN);
        row.child(text(format!("Row {at} of {name}"))).child(knob)
    });
    scroll().fill().children(rows)
}

#[test]
fn only_the_element_that_moves_is_placed() {
    let by = signal(0.0);
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let mover = row().size(10.0, 10.0).background(RED);
        let mover = mover.offset(move || [by.get(), 0.0]);
        column().fill().child(mover).child(rows(0))
    });
    let placed = count(testing::placed_panes, || {
        by.set(5.0);
        app.settle();
    });
    assert_eq!(placed, 1);
}
