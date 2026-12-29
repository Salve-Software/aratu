use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{flush, gestures, mounting};
use crate::{Headless, TouchPhase, column, overlay, row, scroll, signal, text};

#[test]
fn a_tap_reaches_the_nearest_handler_up_the_tree() {
    let taps = Rc::new(Cell::new(0));
    let mut scene = Scene::new();
    let root = row().fill().child(
        row()
            .size(50.0, 50.0)
            .background(RED)
            .on_tap({
                let taps = taps.clone();
                move || taps.set(taps.get() + 1)
            })
            .child(row().size(20.0, 20.0).background(BLUE)),
    );
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let on_child =
        gestures::handlers::tappable_at(&scene, 5.0, 5.0).expect("the parent handles it");
    gestures::handlers::tap(on_child);
    assert_eq!(taps.get(), 1);

    assert_eq!(
        gestures::handlers::tappable_at(&scene, 40.0, 40.0),
        Some(on_child)
    );
    assert_eq!(gestures::handlers::tappable_at(&scene, 80.0, 80.0), None);
}

#[test]
fn an_element_with_no_background_takes_taps_anywhere_in_its_box() {
    let taps = Rc::new(Cell::new(0));
    let mut scene = Scene::new();
    let button = row()
        .size(80.0, 30.0)
        .on_tap({
            let taps = taps.clone();
            move || taps.set(taps.get() + 1)
        })
        .child(text("Send"))
        .child(crate::image(
            aratu_scene::Image::new(1, 1, vec![255; 4]).expect("one texel"),
        ));
    mounting::mount(&mut scene, row().fill().child(button));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let node =
        gestures::handlers::tappable_at(&scene, 70.0, 25.0).expect("the empty part of the box");
    gestures::handlers::tap(node);

    assert_eq!(taps.get(), 1);
    assert_eq!(
        gestures::handlers::tappable_at(&scene, 90.0, 25.0),
        None,
        "outside the box"
    );
}

#[test]
fn a_tap_handler_can_write_the_signal_that_paints_it() {
    let on = signal(false);
    let mut scene = Scene::new();
    let root = row().fill().child(
        row()
            .size(10.0, 10.0)
            .background(move || if on.get() { GREEN } else { RED })
            .on_tap(move || on.update(|value| *value = !*value)),
    );
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    gestures::handlers::tap(gestures::handlers::tappable_at(&scene, 5.0, 5.0).unwrap());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, GREEN);
}

#[test]
fn a_tap_tells_where_it_was_on_the_element() {
    let last = signal(None);
    let board = row().size(200.0, 100.0).on_tap_at(move |tap| {
        last.set(Some(tap));
    });
    let scrolled = signal(40.0_f64);
    let page = move || {
        let above = row().height(60.0).shrink(0.0);
        let below = row().height(900.0).shrink(0.0);
        let board = row().shrink(0.0).child(board).child(row().flex(1.0));
        let list = scroll().fill().position(scrolled);
        list.child(above).child(board).child(below)
    };
    let mut app = Headless::new(300.0, 400.0, 1.0, page);
    app.settle();
    app.tap_at(150.0, 30.0);
    let tap = last.get().expect("a tap");
    assert_eq!((tap.about, tap.size), ([50.0, -40.0], [200.0, 100.0]));
}

#[test]
fn the_second_of_two_quick_taps_is_not_for_what_the_first_one_opened() {
    let taps = signal(Vec::new());
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let is_open = signal(false);
        let button = move |name: &'static str| {
            let tapped = move || {
                taps.update(|taps| taps.push(name));
                is_open.set(true);
            };
            row().absolute().inset(0.0).on_tap(tapped)
        };
        let opened = overlay(is_open, move || button("opened"));
        column().fill().child(button("first")).child(opened)
    });
    app.tap_at(100.0, 100.0);
    app.tap_at(102.0, 100.0);
    app.tap_at(100.0, 100.0);
    assert_eq!(taps.get(), ["first"]);
    app.tap_at(200.0, 200.0);
    assert_eq!(taps.get(), ["first", "opened"], "at another place");
    app.advance(0.5);
    app.tap_at(200.0, 200.0);
    app.tap_at(200.0, 200.0);
    assert_eq!(taps.get().len(), 4, "twice on the same element");
}

#[test]
fn quick_taps_are_double_by_twos_and_a_finger_tells_which_one_it_may_be() {
    let (twice, told) = (signal(0), signal(Vec::new()));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let board = row().fill().on_double_tap(move |_| {
            twice.update(|twice| *twice += 1);
        });
        board.on_touch_within(move |touch| {
            if touch.phase == TouchPhase::Began {
                told.update(|told| told.push(touch.taps));
            }
            false
        })
    });
    for _ in 0..4 {
        app.tap_at(100.0, 100.0);
    }
    assert_eq!((told.get(), twice.get()), (vec![1, 2, 3, 4], 2));
    app.tap_at(200.0, 100.0);
    app.advance(0.5);
    app.tap_at(200.0, 100.0);
    assert_eq!(told.get()[4..], [1, 1], "at another place, and too late");
    assert_eq!(twice.get(), 2);
}
