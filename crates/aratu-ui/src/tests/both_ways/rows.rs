//! Lists whose rows are wider than they are.

use std::cell::Cell;
use std::rc::Rc;

use super::{CELL, RED, VIEW, corner, now, open, swipe};
use crate::host::testing;
use crate::{Element, Headless, Node, Signal, element_ref, list, measured_list, row, signal, text};

fn line_of(columns: usize) -> impl Fn(Signal<usize>) -> Element {
    move |down| {
        let cells = (0..columns).map(move |across| {
            let name = text(move || format!("{across}.{}", down.get()));
            name.size(CELL[0], CELL[1]).shrink(0.0)
        });
        row().children(cells)
    }
}

fn words(down: Signal<usize>) -> Element {
    let is_long = move || down.get() == 50;
    let words = move || {
        let count = if is_long() { 100 } else { 2 };
        format!("{} {}", down.get(), "word ".repeat(count))
    };
    row().background(RED).child(text(words))
}

fn widths(app: &Headless) -> Vec<f32> {
    let layers = app.scene().layers().iter();
    let quads = layers.flat_map(|layer| layer.quads.styles().iter().zip(layer.quads.rects()));
    let rows = quads.filter(|(quad, rect)| quad.fill == RED && rect.w > 0.0);
    let mut widths: Vec<f32> = rows.map(|(_, rect)| rect.w).collect();
    widths.dedup();
    widths
}

#[test]
fn it_goes_both_ways_and_builds_the_rows_near_sight() {
    let (mut app, places) = open(
        list(10_000, CELL[1], line_of(10)).both_ways().fill(),
        [0.0; 2],
    );
    swipe(&mut app, [280.0, 190.0], [-120.0, -90.0]);
    app.settle();
    assert!(now(places).iter().all(|at| *at > 100.0));
    places[0].set(9_999.0);
    places[1].set(200_000.0);
    app.settle();
    assert_eq!(now(places), [700.0, 200_000.0]);
    assert_eq!(corner(&app, "7.5000"), [0.0, 0.0]);
    let rows = testing::mounted_rows();
    assert!(rows.len() < 12 && rows.contains(&5_000), "{rows:?}");
}

#[test]
fn all_rows_are_as_wide_as_the_widest_that_came_in_sight() {
    for is_measured in [false, true] {
        let lines = if is_measured {
            measured_list(1_000, 30.0, words)
        } else {
            list(1_000, 20.0, words)
        };
        let (mut app, places) = open(lines.both_ways().fill(), [0.0; 2]);
        assert_eq!(widths(&app), [VIEW[0]], "they are short");
        places[0].set(500.0);
        app.settle();
        assert_eq!(now(places)[0], 0.0, "it has nowhere to go");

        places[1].set(50.0 * 20.0);
        app.settle();
        let widest = widths(&app);
        assert!(widest.len() == 1 && widest[0] > 2_000.0, "{widest:?}");
        places[0].set(9_999.0);
        app.settle();
        assert_eq!(now(places)[0], f64::from(widest[0] - VIEW[0]));

        let across = now(places)[0];
        places[1].set(500.0 * 20.0);
        app.settle();
        assert_eq!(widths(&app), widest, "and stay so");
        assert_eq!(now(places)[0], across, "nothing jumps");
    }
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn a_wide_row_that_comes_forgets_no_height() {
    let lines = measured_list(1_000, 30.0, words).both_ways().fill();
    let (mut app, places) = open(lines, [0.0; 2]);
    for at in 0..60 {
        places[1].set(f64::from(at) * 16.0);
        app.settle();
    }
    let height = app.find("40 word").map(|row| row.frame[3]);
    let shown = app.find("50 word").expect("the wide one is in sight").frame;
    let above = 50.0 * f64::from(height.unwrap_or(shown[3]));
    assert!((now(places)[1] + f64::from(shown[1]) - above).abs() < 1.0);
}

#[test]
fn it_measures_its_rows_again_once_it_has_another_width() {
    let (wide, list_ref) = (signal(true), element_ref());
    let half = move |down: Signal<usize>| {
        let share = text(move || format!("{}", down.get()))
            .width(move || if wide.get() { 900.0 } else { 350.0 });
        row().child(share.shrink(0.0))
    };
    let across = signal(0.0);
    let mut app = Headless::new(400.0, VIEW[1], 1.0, move || {
        let lines = list(100, 20.0, half).both_ways().height(VIEW[1]);
        let lines = lines.width(move || if wide.get() { 400.0 } else { 300.0 });
        lines.position_across(across).reference(list_ref)
    });
    across.set(9_999.0);
    app.settle();
    assert_eq!(across.get(), 500.0);
    wide.set(false);
    app.settle();
    let frame = list_ref.node().and_then(Node::frame).expect("it is there");
    assert_eq!((frame.w, across.get()), (300.0, 50.0));
}

#[test]
fn rows_are_built_once_and_shown_again() {
    let built = Rc::new(Cell::new(0));
    let builds = Rc::clone(&built);
    let line = line_of(10);
    let lines = list(1_000, CELL[1], move |down| {
        builds.set(builds.get() + 1);
        line(down)
    });
    let (mut app, places) = open(lines.both_ways().fill(), [0.0; 2]);
    for at in 1..100 {
        places[0].set(f64::from(at) * 7.0);
        places[1].set(f64::from(at) * 90.0);
        app.advance(1.0 / 120.0);
    }
    assert_eq!(built.get(), 10, "six in sight, and two at each side");
}

#[test]
#[should_panic(expected = "goes on scrolling the way it did")]
fn a_list_described_again_goes_the_ways_it_did() {
    let rows = || list(3, 20.0, |_| row());
    let shown = element_ref();
    let mut app = Headless::new(300.0, 100.0, 1.0, move || crate::column().reference(shown));
    let (all, list) = (shown.node().expect("it is mounted"), Node::new(rows()));
    all.append(list);
    app.settle();
    list.describe(rows().both_ways());
}
