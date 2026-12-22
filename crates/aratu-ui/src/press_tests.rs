use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::Scene;

use crate::host::{gestures, placing, testing};
use crate::{Rgba, column, mount, row, scroll, show, signal};

const RED: Rgba = Rgba::rgb(255, 0, 0);

fn recorder() -> (Rc<RefCell<Vec<bool>>>, impl FnMut(bool) + 'static) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    (seen, move |down| sink.borrow_mut().push(down))
}

#[test]
fn a_press_goes_down_and_up_around_its_tap() {
    let mut scene = Scene::new();
    let (seen, on_press) = recorder();
    let taps = signal(0);
    let button = row()
        .size(100.0, 40.0)
        .on_press(on_press)
        .on_tap(move || taps.update(|taps| *taps += 1));
    mount(&mut scene, column().fill().child(button), 200.0, 200.0, 1.0);

    gestures::pointer_down(&mut scene, 50.0, 20.0, true, 0.0);
    assert_eq!(*seen.borrow(), [true]);
    assert_eq!(taps.get(), 0, "a tap waits for the lift");

    gestures::pointer_up(&scene, 50.0, 20.0, 0.1);
    assert_eq!(*seen.borrow(), [true, false]);
    assert_eq!(taps.get(), 1);
}

#[test]
fn an_element_with_only_on_press_takes_the_press() {
    let mut scene = Scene::new();
    let (seen, on_press) = recorder();
    let card = row().size(100.0, 40.0).on_press(on_press);
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    gestures::pointer_down(&mut scene, 50.0, 20.0, false, 0.0);
    gestures::pointer_up(&scene, 150.0, 150.0, 0.1);

    assert_eq!(
        *seen.borrow(),
        [true, false],
        "released even when lifted elsewhere"
    );
}

#[test]
fn a_press_that_turns_into_a_scroll_is_released_and_does_not_tap() {
    let mut scene = Scene::new();
    let (seen, on_press) = recorder();
    let taps = signal(0);
    let rows = (0..20).map(|_| row().size(100.0, 40.0).background(RED));
    let list = scroll()
        .fill()
        .child(
            row()
                .size(100.0, 40.0)
                .on_press(on_press)
                .on_tap(move || taps.update(|taps| *taps += 1)),
        )
        .children(rows);
    mount(&mut scene, list, 200.0, 200.0, 1.0);

    gestures::pointer_down(&mut scene, 50.0, 20.0, true, 0.0);
    gestures::pointer_move(50.0, 0.0, 0.02);
    gestures::pointer_move(50.0, -30.0, 0.04);
    gestures::pointer_up(&scene, 50.0, -30.0, 0.06);

    assert_eq!(*seen.borrow(), [true, false]);
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_touch_that_stops_coasting_content_presses_nothing() {
    let mut scene = Scene::new();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let rows = (0..40).map(|_| {
        let sink = seen.clone();
        row()
            .size(100.0, 40.0)
            .on_press(move |down| sink.borrow_mut().push(down))
    });
    mount(
        &mut scene,
        scroll().fill().children(rows),
        200.0,
        200.0,
        1.0,
    );
    gestures::pointer_down(&mut scene, 50.0, 150.0, true, 0.0);
    gestures::pointer_move(50.0, 120.0, 0.01);
    gestures::pointer_move(50.0, 40.0, 0.02);
    assert!(
        gestures::pointer_up(&scene, 50.0, 40.0, 0.03).coasting,
        "the list coasts"
    );
    assert!(testing::coast(0.01));
    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(*seen.borrow(), [true, false], "the fling's own press");

    gestures::pointer_down(&mut scene, 50.0, 100.0, true, 0.05);
    gestures::pointer_up(&scene, 50.0, 100.0, 0.1);

    assert_eq!(seen.borrow().len(), 2, "the touch only caught the list");
}

#[test]
fn a_tap_reaches_no_element_that_took_the_slot_of_the_pressed_one() {
    let mut scene = Scene::new();
    let first = signal(true);
    let taps = signal(0);
    let root = column()
        .fill()
        .child(show(
            move || first.get(),
            move || {
                row()
                    .size(100.0, 40.0)
                    .on_tap(move || taps.update(|taps| *taps += 1))
            },
        ))
        .child(show(
            move || !first.get(),
            move || {
                row()
                    .size(100.0, 40.0)
                    .on_tap(move || taps.update(|taps| *taps += 100))
            },
        ));
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    gestures::pointer_down(&mut scene, 50.0, 20.0, false, 0.0);
    first.set(false);
    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    gestures::pointer_up(&scene, 50.0, 20.0, 0.1);

    assert_eq!(taps.get(), 0, "the element pressed is gone");
}
