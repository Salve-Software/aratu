use std::cell::Cell;
use std::rc::Rc;

use crate::{
    Element, Headless, Signal, Stack, column, horizontal_scroll, list, list_of, row, scroll,
    scroll_to, scroll_to_top, signal, stack,
};

const HEIGHT: f32 = 600.0;
const FRAME: f64 = 1.0 / 120.0;

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(300.0, HEIGHT, 1.0, root)
}

fn numbers(count: u32) -> Signal<Vec<u32>> {
    signal((0..count).collect())
}

// Nobody knows before a row is there that each is taller than the last.
fn uneven(items: Signal<Vec<u32>>, position: Signal<f64>) -> Element {
    let height = |item: u32| 20.0 + (item % 7) as f32 * 15.0;
    list_of(
        items,
        |item| *item,
        move |item| {
            row()
                .height(height(item.get_untracked()))
                .accessibility_label(item.get_untracked().to_string())
        },
    )
    .position(position)
    .fill()
}

fn assert_ends_with(app: &Headless, label: &str) {
    let last = app.find(label).expect("the last row");
    let [_, y, _, height] = last.frame;
    assert!((y + height - HEIGHT).abs() <= 1.0, "{:?}", last.frame);
}

#[test]
fn it_goes_to_the_place_and_not_past_it() {
    let position = signal(0.0);
    let mut app = open(|| {
        let tall = row().height(5_000.0).shrink(0.0);
        scroll().fill().position(position).child(tall)
    });
    scroll_to(position, 900.0);
    assert_eq!(position.get(), 0.0, "it takes its time");
    let mut before = 0.0;
    let mut frames = 0;
    while app.is_moving() {
        app.advance(FRAME);
        let now = position.get();
        assert!(before <= now && now <= 900.0, "{before} {now}");
        assert!(now - before < 100.0, "a jump from {before} to {now}");
        before = now;
        frames += 1;
    }
    assert_eq!(position.get(), 900.0);
    assert!((20..80).contains(&frames), "{frames} frames");

    scroll_to(position, f64::NAN);
    app.settle();
    assert_eq!(position.get(), 0.0);
}

#[test]
fn the_end_is_where_the_measured_rows_have_it() {
    let position = signal(0.0);
    let items = numbers(300);
    let mut app = open(|| uneven(items, position));
    scroll_to(position, f64::MAX);
    app.settle();
    assert_ends_with(&app, "299");

    scroll_to(position, 0.0);
    app.settle();
    assert_eq!(position.get(), 0.0);
    assert_eq!(app.find("0").expect("the first row").frame[1], 0.0);
}

#[test]
fn a_row_that_comes_as_it_leaves_is_the_end() {
    let position = signal(0.0);
    let items = numbers(4);
    let mut app = open(|| uneven(items, position));
    items.update(|items| items.extend(4..30));
    scroll_to(position, f64::MAX);
    app.settle();
    assert_ends_with(&app, "29");

    items.update(|items| items.push(30));
    scroll_to(position, f64::MAX);
    app.settle();
    assert_ends_with(&app, "30");
}

#[test]
fn a_long_way_makes_only_the_rows_near_its_end() {
    let position = signal(0.0);
    let made = Rc::new(Cell::new(0));
    let count = Rc::clone(&made);
    let mut app = open(|| {
        list(100_000, 40.0, move |_| {
            count.set(count.get() + 1);
            row()
        })
        .position(position)
        .fill()
    });
    let at_first = made.replace(0);
    scroll_to(position, f64::MAX);
    app.settle();
    assert_eq!(position.get(), 100_000.0 * 40.0 - f64::from(HEIGHT));
    let screens = 4 * at_first;
    assert!(made.get() <= screens, "{} rows made", made.get());
}

#[test]
fn a_finger_ends_it() {
    let position = signal(0.0);
    let mut app = open(|| {
        let tall = row().height(5_000.0).shrink(0.0);
        scroll().fill().position(position).child(tall)
    });
    scroll_to(position, 1_000.0);
    app.advance(0.05);
    app.press([150.0, 300.0]);
    let there = position.get();
    assert!(there > 0.0 && there < 1_000.0);
    app.advance(0.2);
    app.lift();
    app.settle();
    assert_eq!(position.get(), there);
}

#[test]
fn what_is_not_there_yet_opens_at_the_place() {
    let position = signal(0.0);
    scroll_to(position, f64::MAX);
    let mut app = open(|| {
        let tall = row().height(1_000.0).shrink(0.0);
        scroll().fill().position(position).child(tall)
    });
    app.settle();
    assert_eq!(position.get(), 400.0);
}

fn tall(position: Signal<f64>) -> Element {
    let content = row().height(5_000.0).shrink(0.0);
    scroll().position(position).child(content)
}

#[test]
fn the_top_is_that_of_the_largest_that_goes_down() {
    let positions = [900.0, 800.0, 700.0].map(signal);
    let [notes, rows, chips] = positions;
    let mut app = open(|| {
        let wide = row().width(5_000.0).shrink(0.0);
        let across = horizontal_scroll().position(chips).height(400.0);
        column()
            .fill()
            .child(across.child(wide))
            .child(tall(notes).height(50.0))
            .child(tall(rows).height(150.0))
    });
    app.settle();
    scroll_to_top();
    app.settle();
    assert_eq!(positions.map(Signal::get), [900.0, 0.0, 700.0]);
}

#[test]
fn the_top_is_that_of_the_screen_in_sight() {
    let positions = [signal(900.0), signal(800.0)];
    let screens = Stack::with_screens(0, [1]);
    let mut app = open(move || stack(screens, move |at| tall(positions[at]).fill()));
    app.settle();
    scroll_to_top();
    app.settle();
    assert_eq!(positions.map(Signal::get), [900.0, 0.0]);

    screens.pop();
    app.settle();
    scroll_to_top();
    app.settle();
    assert_eq!(positions.map(Signal::get), [0.0, 0.0]);
}
