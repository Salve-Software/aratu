use super::{BLUE, GREEN, RED};
use crate::host::testing;
use crate::{
    Element, Headless, Signal, Stack, column, horizontal_scroll, row, scroll, show, signal, stack,
    tabs, text,
};

const TABS: usize = 6;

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

struct App {
    app: Headless,
    screens: Stack<usize>,
    selected: Signal<usize>,
    count: Signal<u32>,
}

fn with_tabs(opened: usize) -> App {
    let (screens, selected, count) = (Stack::new(0), signal(0), signal(10));
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        stack(screens, move |screen| {
            if screen != 0 {
                return column().fill().background(RED).child(text("Details"));
            }
            let bar = text(move || count.get().to_string());
            let pages = row().flex(1.0).child(tabs(selected, TABS, rows));
            column().fill().child(bar.height(20.0)).child(pages)
        })
    });
    for tab in (0..opened).rev() {
        selected.set(tab);
        app.settle();
    }
    App {
        app,
        screens,
        selected,
        count,
    }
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

#[test]
fn a_text_that_changes_arranges_no_layers() {
    let App {
        mut app,
        count: number,
        ..
    } = with_tabs(TABS);
    let arranged = count(testing::arranged_layers, || {
        number.set(11);
        app.settle();
    });
    assert_eq!(arranged, 0);
}

#[test]
fn a_float_that_grows_goes_over_the_ones_it_covers() {
    let is_large = signal(false);
    let mut app = Headless::new(200.0, 400.0, 1.0, move || {
        let square = |color| row().absolute().size(20.0, 20.0).background(color);
        let below = square(RED).left(60.0);
        let grows = column().absolute().background(BLUE);
        let grows = grows.child(show(is_large, || row().size(100.0, 10.0)));
        let grows = grows.child(row().size(20.0, 10.0));
        column().fill().child(below.opacity(|| 1.0)).child(grows)
    });
    let color = |app: &Headless| super::quad_at(app.scene(), 70.0, 5.0).1.fill;
    assert_eq!(color(&app), RED);
    is_large.set(true);
    app.settle();
    assert_eq!(color(&app), BLUE);
}

#[test]
fn only_what_tells_how_far_it_went_is_followed() {
    let position = signal(0.0);
    let app = Headless::new(200.0, 400.0, 1.0, move || {
        let shelves = (0..10).map(|_| horizontal_scroll().height(20.0).child(row().width(400.0)));
        scroll().fill().position(position).children(shelves)
    });
    assert_eq!(testing::followed_scrollers(), 1);
    drop(app);
}
