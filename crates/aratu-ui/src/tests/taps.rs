//! What a tap reaches.

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{gestures, mounting, placing};
use crate::{row, signal, text};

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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    let on_child =
        gestures::listeners::tappable_at(&scene, 5.0, 5.0).expect("the parent handles it");
    gestures::listeners::tap(on_child);
    assert_eq!(taps.get(), 1);

    assert_eq!(
        gestures::listeners::tappable_at(&scene, 40.0, 40.0),
        Some(on_child)
    );
    assert_eq!(gestures::listeners::tappable_at(&scene, 80.0, 80.0), None);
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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    let node =
        gestures::listeners::tappable_at(&scene, 70.0, 25.0).expect("the empty part of the box");
    gestures::listeners::tap(node);

    assert_eq!(taps.get(), 1);
    assert_eq!(
        gestures::listeners::tappable_at(&scene, 90.0, 25.0),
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
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    gestures::listeners::tap(gestures::listeners::tappable_at(&scene, 5.0, 5.0).unwrap());
    placing::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(quad_at(&scene, 5.0, 5.0).1.fill, GREEN);
}
