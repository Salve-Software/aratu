//! Fingers that an element takes as soon as they go down.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use aratu_scene::Scene;
use aratu_shell::Pointer;

use crate::host::{flush, gestures};
use crate::{Element, Rgba, Touch, TouchPhase, column, effect, mount, row, scroll, signal};

const ONE: Pointer = Pointer::Touch(0);
const TWO: Pointer = Pointer::Touch(1);

type Seen = Rc<RefCell<Vec<Touch>>>;

fn pad(seen: &Seen) -> Element {
    let seen = Rc::clone(seen);
    let pad = row().size(200.0, 100.0).shrink(0.0);
    pad.on_touch(move |touch| seen.borrow_mut().push(touch))
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 300.0, 1.0);
    scene
}

fn told(seen: &Seen) -> Vec<(TouchPhase, u32, [f32; 2])> {
    let seen = std::mem::take(&mut *seen.borrow_mut());
    let told = seen.into_iter();
    told.map(|touch| (touch.phase, touch.finger, touch.at))
        .collect()
}

#[test]
fn a_touch_is_told_from_the_first_point_and_scrolls_nothing() {
    let (seen, position) = (Seen::default(), signal(20.0));
    let page = scroll().fill().position(position);
    let above = row().size(200.0, 50.0).shrink(0.0);
    let below = row().size(200.0, 900.0).shrink(0.0);
    let mut scene = open(page.child(above).child(pad(&seen)).child(below));
    gestures::finger_down(&mut scene, ONE, [60.0, 40.0], 0.0);
    assert_eq!(told(&seen), [(TouchPhase::Began, 0, [60.0, 10.0])]);
    gestures::finger_move(ONE, [60.0, 41.0], 0.01);
    gestures::finger_move(ONE, [62.0, 90.0], 0.02);
    gestures::finger_up(&scene, ONE, [62.0, 90.0], 0.03);
    flush::flush(&mut scene, 200.0, 300.0, 1.0);
    let wanted = [
        (TouchPhase::Moved, 0, [60.0, 11.0]),
        (TouchPhase::Moved, 0, [62.0, 60.0]),
        (TouchPhase::Ended, 0, [62.0, 60.0]),
    ];
    assert_eq!(told(&seen), wanted);
    assert_eq!(position.get(), 20.0);

    gestures::finger_down(&mut scene, ONE, [60.0, 200.0], 1.0);
    gestures::finger_move(ONE, [60.0, 180.0], 1.02);
    gestures::finger_move(ONE, [60.0, 150.0], 1.04);
    gestures::finger_up(&scene, ONE, [60.0, 150.0], 2.0);
    flush::flush(&mut scene, 200.0, 300.0, 1.0);
    assert!(position.get() > 20.0, "the page scrolls next to it");
}

#[test]
fn each_finger_has_its_number_and_a_touch_can_be_cancelled() {
    let seen = Seen::default();
    let mut scene = open(column().fill().child(pad(&seen)));
    gestures::finger_down(&mut scene, ONE, [10.0, 10.0], 0.0);
    gestures::finger_down(&mut scene, TWO, [90.0, 10.0], 0.01);
    gestures::finger_move(ONE, [10.0, 30.0], 0.02);
    gestures::finger_up(&scene, TWO, [90.0, 10.0], 0.03);
    gestures::pointer_cancel(0.04);
    let wanted = [
        (TouchPhase::Began, 0, [10.0, 10.0]),
        (TouchPhase::Began, 1, [90.0, 10.0]),
        (TouchPhase::Moved, 0, [10.0, 30.0]),
        (TouchPhase::Ended, 1, [90.0, 10.0]),
        (TouchPhase::Cancelled, 0, [10.0, 30.0]),
    ];
    assert_eq!(told(&seen), wanted);
}

#[test]
fn points_that_come_together_are_all_told_and_what_follows_them_changes_once() {
    let (points, changes) = (signal(Vec::new()), Rc::new(Cell::new(0)));
    let pad = row().size(200.0, 100.0).shrink(0.0);
    let pad =
        pad.on_touch(move |touch| points.update(|points| points.push((touch.time, touch.at))));
    let mut scene = open(column().fill().child(pad));
    let counted = Rc::clone(&changes);
    effect(move || {
        points.with(Vec::len);
        counted.set(counted.get() + 1);
    });
    gestures::finger_down(&mut scene, ONE, [10.0, 10.0], 5.0);
    assert!(gestures::is_taken(ONE));
    let path = [
        ([12.0, 10.0], 5.25),
        ([14.0, 12.0], 5.5),
        ([16.0, 15.0], 5.75),
    ];
    gestures::finger_traced(ONE, path.into_iter(), None);
    assert_eq!(changes.get(), 3);
    let millis = Duration::from_millis;
    let wanted = [
        (millis(0), [10.0, 10.0]),
        (millis(250), [12.0, 10.0]),
        (millis(500), [14.0, 12.0]),
        (millis(750), [16.0, 15.0]),
    ];
    assert_eq!(points.get(), wanted);
    gestures::finger_up(&scene, ONE, [16.0, 15.0], 6.0);
    assert!(!gestures::is_taken(ONE));
}

#[test]
fn the_last_point_for_a_frame_tells_where_the_finger_will_be() {
    let seen = Seen::default();
    let mut scene = open(column().fill().padding(20.0).child(pad(&seen).scale(0.5)));
    gestures::finger_down(&mut scene, ONE, [80.0, 70.0], 1.0);
    for frame in 1..4 {
        let points = [1, 2].map(|part| {
            let time = f64::from(2 * frame + part - 2) / 240.0;
            ([80.0 + 600.0 * time as f32, 70.0], 1.0 + time)
        });
        let [_, (_, last)] = points;
        gestures::finger_traced(ONE, points.into_iter(), Some(last + 0.010));
    }
    gestures::finger_up(&scene, ONE, [95.0, 70.0], 1.03);
    let ahead: Vec<f32> = (seen.borrow().iter())
        .map(|touch| (touch.ahead[0] - touch.at[0]).round())
        .collect();
    assert_eq!(ahead, [0.0, 0.0, 10.0, 0.0, 10.0, 0.0, 10.0, 0.0]);
}

#[test]
fn a_button_on_the_element_keeps_its_taps() {
    let (seen, taps) = (Seen::default(), signal(0));
    let clear = row().size(40.0, 40.0).background(Rgba::BLACK);
    let clear = clear.on_tap(move || taps.update(|taps| *taps += 1));
    let mut scene = open(column().fill().child(pad(&seen).child(clear)));
    let mut tap = |at| {
        gestures::finger_down(&mut scene, ONE, at, 0.0);
        gestures::finger_up(&scene, ONE, at, 0.05);
    };
    tap([20.0, 20.0]);
    assert_eq!((taps.get(), told(&seen).len()), (1, 0));
    tap([80.0, 20.0]);
    assert_eq!((taps.get(), told(&seen).len()), (1, 2));
}

#[test]
fn an_element_that_leaves_during_a_touch_is_told_nothing_more() {
    let (seen, is_shown) = (Seen::default(), signal(true));
    let pads = Rc::clone(&seen);
    let pad = crate::show(move || is_shown.get(), move || pad(&pads));
    let mut scene = open(column().fill().child(pad));
    gestures::finger_down(&mut scene, ONE, [10.0, 10.0], 0.0);
    is_shown.set(false);
    flush::flush(&mut scene, 200.0, 300.0, 1.0);
    gestures::finger_move(ONE, [10.0, 30.0], 0.02);
    gestures::finger_up(&scene, ONE, [10.0, 30.0], 0.03);
    assert_eq!(told(&seen).len(), 1);
}
