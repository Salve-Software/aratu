//! Content in a row that scrolls sideways first, and down too.

use super::shown::{BLUE, place, thumbs};
use super::{Places, RED, VIEW, cell, corner, now, open, swipe};
use crate::{Element, Headless, column, horizontal_scroll, list, scroll, signal};

fn columns(lines: impl Fn(usize) -> usize + 'static) -> impl Iterator<Item = Element> {
    (0..10).map(move |across| {
        let cells = (0..lines(across)).map(move |down| cell(across, down));
        column().shrink(0.0).background(RED).children(cells)
    })
}

fn board(lines: impl Fn(usize) -> usize + 'static) -> Element {
    let board = horizontal_scroll().fill().both_ways();
    board.children(columns(lines))
}

fn open_row(root: Element) -> (Headless, Places) {
    let (app, [down, across]) = open(root, [0.0, 0.0]);
    (app, [across, down])
}

#[test]
fn a_finger_takes_a_row_along_both_ways() {
    let (mut app, places) = open_row(board(|_| 20));
    assert_eq!(corner(&app, "2.3"), [200.0, 120.0]);
    swipe(&mut app, [280.0, 190.0], [-90.0, -60.0]);
    app.settle();
    let [across, down] = now(places);
    assert!(across > 80.0 && down > 50.0, "{across} {down}");
    places[0].set(9_999.0);
    places[1].set(9_999.0);
    app.settle();
    assert_eq!(now(places), [700.0, 600.0]);
    assert_eq!(corner(&app, "9.19"), [200.0, 160.0]);
}

#[test]
fn it_is_the_same_whichever_way_was_asked_for_first() {
    let first = scroll().fill().both_ways().horizontal();
    let (mut app, places) = open_row(first.children(columns(|_| 20)));
    places[0].set(120.0);
    places[1].set(90.0);
    app.settle();
    assert_eq!(now(places), [120.0, 90.0]);
    assert_eq!(corner(&app, "2.3"), [80.0, 30.0]);
}

#[test]
fn what_stretches_in_a_row_is_as_tall_as_the_tallest() {
    let (mut app, places) = open_row(board(|across| if across == 1 { 20 } else { 2 }));
    places[1].set(600.0);
    app.settle();
    let layer = app.scene().hit_test(5.0, VIEW[1] - 5.0);
    let layer = layer.expect("a short column goes on to the end").layer;
    let columns = app.scene()[layer].quads.rects().iter();
    let mut heights = columns.map(|rect| rect.h).filter(|height| *height > 0.0);
    assert!(heights.all(|height| height == 800.0));
}

#[test]
fn a_row_that_is_not_taller_goes_only_sideways() {
    let (mut app, places) = open_row(board(|_| 3));
    swipe(&mut app, [280.0, 190.0], [-90.0, -60.0]);
    app.settle();
    let [across, down] = now(places);
    assert!(across > 80.0 && down == 0.0, "{across} {down}");
}

#[test]
fn a_horizontal_list_goes_only_sideways() {
    let items = || list(|| 50, 100.0, |index| cell(index.get(), 0).height(500.0));
    let both = [
        items().horizontal().both_ways(),
        items().both_ways().horizontal(),
    ];
    for list in both {
        let (mut app, places) = open_row(list.fill());
        swipe(&mut app, [280.0, 190.0], [-90.0, -60.0]);
        app.settle();
        let [across, down] = now(places);
        assert!(across > 80.0 && down == 0.0, "{across} {down}");
    }
}

#[test]
fn the_first_indicator_of_a_row_is_at_the_bottom() {
    let (app, _) = open_row(board(|_| 20).scroll_indicator(BLUE));
    let [thumb] = thumbs(app.scene())[..] else {
        panic!("one for the way of the row");
    };
    let shown = place(thumb);
    assert_eq!([shown.x, shown.y + shown.h, shown.h], [2.0, 198.0, 3.0]);
}

#[test]
fn a_row_opens_where_its_two_signals_say() {
    let (across, down) = (signal(250.0), signal(130.0));
    let root = board(|_| 20).position(across).position_across(down);
    let app = Headless::new(VIEW[0], VIEW[1], 1.0, move || root);
    assert_eq!(corner(&app, "3.4"), [50.0, 30.0]);
}
