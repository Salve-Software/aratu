//! Content that scrolls down and sideways at once.

mod in_a_row;
mod readers;
mod rows;
mod shown;

use std::time::Instant;

use aratu_scene::Scene;

use crate::host::{baking, flush, scrolling, testing};
use crate::{
    Element, Headless, Insets, Rgba, Signal, column, effect, fling, horizontal_scroll, mount, row,
    scroll, signal, text, untrack,
};

const VIEW: [f32; 2] = [300.0, 200.0];
const CELL: [f32; 2] = [100.0, 40.0];
const RED: Rgba = Rgba::rgb(255, 0, 0);

type Places = [Signal<f64>; 2];

fn cell(across: usize, down: usize) -> Element {
    let name = text(format!("{across}.{down}"));
    name.size(CELL[0], CELL[1]).shrink(0.0)
}

fn table([columns, lines]: [usize; 2]) -> Element {
    let line = move |down| {
        let cells = (0..columns).map(move |across| cell(across, down));
        row().shrink(0.0).background(RED).children(cells)
    };
    scroll().fill().both_ways().children((0..lines).map(line))
}

fn with_thumbs(content: Element, color: Rgba) -> Element {
    let content = content.scroll_indicator(color);
    content.scroll_indicator_across(color)
}

fn open(root: Element, at_first: [f64; 2]) -> (Headless, Places) {
    let places = at_first.map(signal);
    let root = root.position_across(places[0]).position(places[1]);
    let app = Headless::new(VIEW[0], VIEW[1], 1.0, move || root);
    (app, places)
}

fn corner(app: &Headless, label: &str) -> [f32; 2] {
    let found = app.find(label).unwrap_or_else(|| panic!("no {label:?}"));
    [found.frame[0], found.frame[1]]
}

fn now(places: Places) -> [f64; 2] {
    places.map(Signal::get)
}

fn swipe(app: &mut Headless, from: [f32; 2], by: [f32; 2]) {
    app.press(from);
    app.move_finger([from[0] + by[0], from[1] + by[1]], 0.1);
    app.lift();
}

#[test]
fn a_finger_takes_the_content_along_both_ways() {
    let (mut app, places) = open(table([10, 20]), [100.0, 80.0]);
    assert_eq!(corner(&app, "2.3"), [100.0, 40.0]);
    app.press([200.0, 150.0]);
    app.move_finger([170.0, 130.0], 0.1);
    let (before, cell) = (now(places), corner(&app, "2.3"));
    app.move_finger([110.0, 145.0], 0.2);
    let [across, down] = now(places);
    assert!((across - before[0] - 60.0).abs() < 0.01, "{across}");
    assert!((down - before[1] + 15.0).abs() < 0.01, "{down}");
    assert_eq!(corner(&app, "2.3"), [cell[0] - 60.0, cell[1] + 15.0]);
    app.move_finger([400.0, 600.0], 0.2);
    assert_eq!(now(places), [0.0, 0.0], "it ends at the corner");
}

#[test]
fn what_the_finger_threw_goes_on_in_its_direction() {
    let (mut app, places) = open(table([60, 100]), [0.0, 0.0]);
    app.press([280.0, 190.0]);
    app.move_finger([40.0, 160.0], 0.15);
    let before = now(places);
    app.lift();
    assert!(!app.needs_frames(), "the compositor plays it");
    app.settle();
    let after = now(places);
    let [across, down] = [0, 1].map(|at| after[at] - before[at]);
    assert!(across > 300.0, "{across}");
    let least = across.min(down * 8.0) / across.max(down * 8.0);
    assert!(least > 0.99, "{across} and {down} are not 8 to 1");
}

#[test]
fn one_way_ends_at_its_edge_while_the_other_goes_on() {
    for is_elastic in [false, true] {
        let table = table([10, 100]).overscroll(is_elastic);
        let (mut app, places) = open(table, [650.0, 0.0]);
        swipe(&mut app, [280.0, 190.0], [-150.0, -150.0]);
        assert!(!app.needs_frames(), "the compositor plays both");
        let mut farthest: f32 = 0.0;
        while now(places)[1] < 400.0 {
            app.advance(1.0 / 120.0);
            let [across, _] = corner(&app, &format!("9.{}", (now(places)[1] / 40.0) as usize));
            farthest = farthest.min(across - 200.0);
        }
        assert_eq!(farthest < -5.0, is_elastic, "{farthest}");
        assert_eq!(now(places)[0], 700.0);
        app.settle();
        assert!(now(places)[1] > 500.0);
        let last = format!("9.{}", (now(places)[1] / 40.0) as usize + 1);
        assert_eq!(corner(&app, &last)[0], 200.0, "back at its edge");
    }
}

#[test]
fn what_reads_both_places_hears_of_them_at_once() {
    let (mut app, places) = open(table([10, 20]), [0.0, 0.0]);
    let heard = signal(Vec::new());
    effect(move || {
        let at = now(places);
        untrack(|| heard.update(|heard| heard.push(at)));
    });
    app.press([250.0, 150.0]);
    app.move_finger([150.0, 50.0], 0.1);
    let heard = heard.get();
    assert!(heard.len() > 5, "{heard:?}");
    let steps = heard.windows(2);
    assert!(
        { steps }.all(|step| step[1][0] > step[0][0] && step[1][1] > step[0][1]),
        "{heard:?}"
    );
}

#[test]
fn content_pulled_past_a_corner_goes_back_to_it() {
    let (mut app, places) = open(table([10, 20]).overscroll(true), [0.0, 0.0]);
    app.press([50.0, 50.0]);
    app.move_finger([170.0, 130.0], 0.2);
    let [across, down] = corner(&app, "0.0");
    assert!(across > 30.0 && down > 20.0 && across > down);
    assert_eq!(now(places), [0.0, 0.0]);
    app.lift();
    assert!(!app.needs_frames(), "the compositor takes it back");
    app.settle();
    assert_eq!(corner(&app, "0.0"), [0.0, 0.0]);
}

#[test]
fn it_is_told_to_go_where_frames_would_take_it() {
    let view = |scene: &mut Scene| flush::flush(scene, VIEW[0], VIEW[1], 1.0);
    for (at, by) in [
        ([0.0, 0.0], -120.0),
        ([600.0, 0.0], -120.0),
        ([300.0, 90.0], 120.0),
    ] {
        let mut scene = Scene::new();
        let (across, down) = (signal(at[0]), signal(at[1]));
        let table = table([10, 100]).position_across(across).position(down);
        let table = with_thumbs(table.overscroll(true), Rgba::BLACK);
        mount(&mut scene, table, VIEW[0], VIEW[1], 1.0);
        testing::drag_begin(&scene, 150.0, 100.0, 0.0);
        for step in 1..=5 {
            let part = by * step as f32 / 5.0;
            testing::drag_move(150.0 + part, 100.0 + 0.8 * part, 0.01 * f64::from(step));
            view(&mut scene);
        }
        assert!(testing::drag_end(0.05), "it coasts");

        let start = Instant::now();
        assert!(baking::bake(&mut scene));
        assert!(!scrolling::needs_inertia_frames(), "no frame is needed");
        let layers = scene.layers().iter().enumerate();
        let told = layers.filter_map(|(at, layer)| Some((at, layer.track()?.places().to_vec())));
        let told: Vec<_> = told.collect();
        assert_eq!(told.len(), 3, "the content and two thumbs");

        baking::unbake_at(start);
        view(&mut scene);
        for step in 1..told[0].1.len() {
            testing::coast(1.0 / 120.0);
            view(&mut scene);
            for (layer, places) in &told {
                let (shown, told) = (scene.layers()[*layer].offset(), places[step].offset);
                let is_there = [0, 1].map(|axis| (shown[axis] - told[axis]).abs() <= 1.0);
                assert_eq!(is_there, [true; 2], "{step}: {shown:?} and {told:?}");
            }
        }
        assert!(!scrolling::needs_inertia_frames(), "all end at once");
    }
}

#[test]
fn a_wheel_moves_it_both_ways() {
    let mut scene = Scene::new();
    let (across, down) = (signal(0.0), signal(0.0));
    let table = table([10, 20]).position_across(across).position(down);
    mount(&mut scene, table, VIEW[0], VIEW[1], 1.0);
    for (by, expected) in [
        ([30.0, 12.0], [30.0, 12.0]),
        ([5.0, 40.0], [35.0, 52.0]),
        ([900.0, -4.0], [700.0, 48.0]),
    ] {
        assert!(scrolling::scroll_at(&scene, 20.0, 20.0, by[0], by[1]));
        flush::flush(&mut scene, VIEW[0], VIEW[1], 1.0);
        assert_eq!([across.get(), down.get()], expected);
    }
}

#[test]
fn it_opens_where_it_is_told_and_goes_where_a_signal_says() {
    let (mut app, places) = open(table([10, 20]), [250.0, 130.0]);
    assert_eq!(corner(&app, "3.4"), [50.0, 30.0]);
    places[0].set(420.0);
    app.settle();
    assert_eq!(corner(&app, "5.4"), [80.0, 30.0]);
    places[1].set(9_999.0);
    places[0].set(-7.0);
    app.settle();
    assert_eq!(now(places), [0.0, 600.0]);
    fling(places[0], 900.0);
    app.settle();
    let [across, down] = now(places);
    assert!(across > 300.0 && down == 600.0, "{across} {down}");
}

#[test]
fn content_rests_inside_of_what_covers_each_side() {
    let bars = Insets {
        top: 50.0,
        bottom: 30.0,
        left: 20.0,
        right: 10.0,
    };
    let (mut app, places) = open(table([10, 20]).content_insets(bars), [0.0, 0.0]);
    assert_eq!(corner(&app, "0.0"), [20.0, 50.0]);
    assert_eq!(now(places), [-20.0, -50.0]);
    places[0].set(9_999.0);
    places[1].set(9_999.0);
    app.settle();
    assert_eq!(now(places), [710.0, 630.0]);
    assert_eq!(corner(&app, "9.19"), [190.0, 130.0]);
}

#[test]
fn a_finger_stops_it_where_it_is() {
    let (mut app, places) = open(table([60, 100]), [0.0, 0.0]);
    swipe(&mut app, [280.0, 190.0], [-150.0, -100.0]);
    app.advance(0.1);
    app.press([100.0, 100.0]);
    let stopped = now(places);
    app.advance(0.3);
    assert_eq!(now(places), stopped);
    app.lift();
    app.settle();
    assert_eq!(now(places), stopped);
}

#[test]
fn pages_are_turned_both_ways() {
    let pages = scroll().fill().both_ways().paged();
    let line = |down: usize| {
        let pages = (0..3).map(move |across| cell(across, down).size(VIEW[0], VIEW[1]));
        row().shrink(0.0).children(pages)
    };
    let (mut app, places) = open(pages.children((0..3).map(line)), [0.0, 0.0]);
    swipe(&mut app, [280.0, 190.0], [-120.0, -90.0]);
    app.settle();
    assert_eq!(now(places), [300.0, 200.0]);
    swipe(&mut app, [280.0, 100.0], [-120.0, 0.0]);
    app.settle();
    assert_eq!(now(places), [600.0, 200.0]);
}

#[test]
fn a_page_around_it_goes_on_once_it_is_at_its_end() {
    let (outer, places) = (signal(0.0), [0.0, 0.0].map(signal));
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let map = table([10, 6])
            .position_across(places[0])
            .position(places[1]);
        let map = column().height(150.0).shrink(0.0).child(map);
        let rest = column().height(900.0).shrink(0.0);
        scroll().fill().position(outer).child(map).child(rest)
    });
    swipe(&mut app, [150.0, 140.0], [-12.0, -120.0]);
    app.settle();
    assert_eq!(now(places)[1], 90.0, "the map first, to its end");
    assert_eq!(outer.get(), 0.0);
    let across = now(places)[0];
    swipe(&mut app, [150.0, 140.0], [-12.0, -120.0]);
    app.settle();
    assert!(outer.get() > 100.0, "{}", outer.get());
    assert_eq!(now(places), [across, 90.0], "the page alone");
}

#[test]
fn a_shelf_and_a_table_side_by_side_take_the_fingers_that_are_theirs() {
    let (shelf, places) = (signal(0.0), [0.0, 0.0].map(signal));
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let cards = (0..10).map(|at| cell(at, 0));
        let cards = horizontal_scroll().position(shelf).children(cards);
        let table = table([10, 20])
            .position_across(places[0])
            .position(places[1]);
        let inside = column().height(400.0).shrink(0.0).child(table);
        let cards = cards.height(40.0).shrink(0.0);
        column().fill().child(cards).child(inside)
    });
    swipe(&mut app, [250.0, 20.0], [-100.0, -30.0]);
    app.settle();
    assert!(shelf.get() > 100.0 && now(places) == [0.0, 0.0]);
    let before = shelf.get();
    swipe(&mut app, [250.0, 180.0], [-100.0, -60.0]);
    app.settle();
    assert_eq!(shelf.get(), before);
    assert!(now(places).iter().all(|at| *at > 50.0));
}

#[test]
fn it_stays_where_it_is_while_locked() {
    let is_locked = signal(true);
    let (mut app, places) = open(table([10, 20]).scroll_locked(is_locked), [0.0, 0.0]);
    swipe(&mut app, [280.0, 190.0], [-120.0, -90.0]);
    app.settle();
    assert_eq!(now(places), [0.0, 0.0]);
    is_locked.set(false);
    app.settle();
    swipe(&mut app, [280.0, 190.0], [-120.0, -90.0]);
    is_locked.set(true);
    let stopped = now(places);
    app.settle();
    assert_eq!(now(places), stopped, "it stops both ways");
    assert!(stopped.iter().all(|at| *at > 50.0));
}

#[test]
fn what_goes_sideways_only_or_clips_is_not_changed_by_it() {
    let sideways = |root: Element| {
        let (mut app, places) = open(root, [0.0, 0.0]);
        swipe(&mut app, [280.0, 190.0], [-120.0, -90.0]);
        app.settle();
        now(places)
    };
    let cells = || (0..10).map(|at| cell(at, 0));
    let shelf = || horizontal_scroll().fill().children(cells());
    let alone = sideways(shelf());
    assert_eq!(sideways(shelf().both_ways()), alone);
    assert_eq!(
        sideways(scroll().both_ways().horizontal().fill().children(cells())),
        alone
    );
    assert_eq!(
        sideways(column().fill().clip().both_ways().children(cells())),
        [0.0, 0.0]
    );
}
