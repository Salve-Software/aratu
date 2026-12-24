//! What a finger touches where a scroll element draws nothing.

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::Scene;

use crate::host::{flush, gestures, scrolling, testing};
use crate::{
    Element, PanAxis, Rgba, Signal, column, horizontal_scroll, list, mount, row, scroll, signal,
};

fn card(inside: Element) -> Element {
    let white = column().size(300.0, 200.0).background(Rgba::WHITE);
    white.shrink(0.0).child(inside)
}

fn page(position: Signal<f64>, inside: Element) -> Scene {
    let below = row().height(900.0).shrink(0.0).background(Rgba::BLACK);
    let whole = scroll().fill().position(position);
    open(whole.child(card(inside)).child(below))
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    scene
}

fn rows(position: Signal<f64>) -> Element {
    let empty = |_| row().height(50.0);
    list(20, 50.0, empty).flex(1.0).position(position)
}

fn shelf(position: Signal<f64>) -> Element {
    let empty = || row().size(200.0, 100.0).shrink(0.0);
    let shelf = horizontal_scroll().position(position);
    shelf.child(empty()).child(empty()).child(empty())
}

fn drag(scene: &mut Scene, from: [f32; 2], by: [f32; 2]) {
    testing::drag_begin(scene, from[0], from[1], 0.0);
    for step in 1..=4 {
        let part = step as f32 / 4.0;
        let [x, y] = [0, 1].map(|axis| from[axis] + by[axis] * part);
        testing::drag_move(x, y, f64::from(step) * 0.02);
        flush::flush(scene, 300.0, 400.0, 1.0);
    }
    testing::drag_end(1.0);
}

#[test]
fn a_drag_there_scrolls_the_list_and_not_the_page_behind_it() {
    let (inner, outer) = (signal(0.0), signal(0.0));
    let mut scene = page(outer, rows(inner));
    drag(&mut scene, [150.0, 100.0], [0.0, -80.0]);
    assert!(inner.get() > 0.0);
    assert_eq!(outer.get(), 0.0);

    drag(&mut scene, [150.0, 300.0], [0.0, -80.0]);
    assert!(outer.get() > 0.0, "below the card");
}

#[test]
fn a_shelf_moves_with_a_drag_there() {
    let (across, down) = (signal(0.0), signal(0.0));
    let mut scene = page(down, shelf(across));
    drag(&mut scene, [150.0, 50.0], [-80.0, 0.0]);
    assert!(across.get() > 0.0);
    drag(&mut scene, [150.0, 50.0], [0.0, -80.0]);
    assert!(down.get() > 0.0, "the page takes what goes down");
}

#[test]
fn the_wheel_there_scrolls_the_list() {
    let (inner, outer) = (signal(0.0), signal(0.0));
    let mut scene = page(outer, rows(inner));
    assert!(scrolling::scroll_at(&scene, 150.0, 100.0, 0.0, 30.0));
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!((inner.get(), outer.get()), (30.0, 0.0));
}

#[test]
fn a_sheet_around_a_list_takes_the_drag_once_the_list_is_at_its_start() {
    let (position, pans) = (signal(60.0), Rc::new(Cell::new(0)));
    let seen = Rc::clone(&pans);
    let sheet = card(rows(position)).on_pan(PanAxis::Vertical, move |_| seen.set(seen.get() + 1));
    let mut scene = open(sheet);
    let mut pull = || {
        testing::pointer_down(&mut scene, 150.0, 50.0, true, 0.0);
        testing::pointer_move(150.0, 80.0, 0.02);
        testing::pointer_move(150.0, 180.0, 0.04);
        testing::pointer_up(&scene, 150.0, 180.0, 1.0);
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
    };
    pull();
    assert_eq!((position.get(), pans.get()), (0.0, 0));
    pull();
    assert!(pans.get() > 0);
}

#[test]
fn a_tap_there_reaches_what_is_around_the_list_and_not_what_is_behind_it() {
    let tapped = Rc::new(Cell::new(""));
    let tell = |name: &'static str| {
        let tapped = Rc::clone(&tapped);
        move || tapped.set(name)
    };
    let behind = row().size(300.0, 400.0).background(Rgba::BLACK);
    let behind = behind.absolute().on_tap(tell("behind"));
    let around = column().size(300.0, 200.0).on_tap(tell("around"));
    let around = around.absolute().child(rows(signal(0.0)));
    let mut scene = open(row().fill().child(behind).child(around));
    let mut tap = |y| {
        let target = gestures::handlers::tappable_at(&scene, 150.0, y);
        gestures::handlers::tap(target.expect("a handler"));
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
        tapped.take()
    };
    assert_eq!((tap(100.0), tap(300.0)), ("around", "behind"));

    let behind = row().fill().background(Rgba::BLACK).on_tap(|| {});
    let above = column().size(300.0, 200.0).absolute();
    let above = above.child(rows(signal(0.0)));
    let scene = open(row().fill().child(behind).child(above));
    let is_tapped = |y| gestures::handlers::tappable_at(&scene, 150.0, y).is_some();
    assert_eq!((is_tapped(100.0), is_tapped(300.0)), (false, true));
}

#[test]
fn a_box_over_the_list_is_touched_first() {
    let (inner, outer) = (signal(0.0), signal(0.0));
    let above = row().size(300.0, 60.0).background(Rgba::BLACK).absolute();
    let inside = column().flex(1.0).child(rows(inner)).child(above);
    let mut scene = page(outer, inside);
    drag(&mut scene, [150.0, 50.0], [0.0, -45.0]);
    assert_eq!(inner.get(), 0.0);
    assert!(outer.get() > 0.0);
}
