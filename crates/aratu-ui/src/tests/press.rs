use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::Scene;

use crate::host::{flush, scrolling, testing};
use crate::{Headless, Rgba, column, mount, row, scroll, show, signal};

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

    testing::pointer_down(&mut scene, 50.0, 20.0, true, 0.0);
    assert_eq!(*seen.borrow(), [true]);
    assert_eq!(taps.get(), 0, "a tap waits for the lift");

    testing::pointer_up(&scene, 50.0, 20.0, 0.1);
    assert_eq!(*seen.borrow(), [true, false]);
    assert_eq!(taps.get(), 1);
}

fn faded(app: &Headless) -> f32 {
    let layers = app.scene().layers().iter();
    let opacities = layers.map(|layer| layer.placement().opacity);
    opacities.fold(1.0, f32::min)
}

#[test]
fn a_card_fades_while_a_finger_is_on_it() {
    for hears_first in [false, true] {
        let (seen, on_press) = recorder();
        let mut app = Headless::new(200.0, 200.0, 1.0, move || {
            let card = row().size(100.0, 40.0).background(RED).on_tap(|| ());
            column().child(if hears_first {
                card.on_press(on_press).fade_on_press()
            } else {
                card.fade_on_press().on_press(on_press)
            })
        });
        app.press([50.0, 20.0]);
        app.advance(0.04);
        assert!(faded(&app) > 0.9, "as when a scroll begins");
        app.advance(0.2);
        assert_eq!(faded(&app), 0.5);
        app.lift();
        app.settle();
        assert_eq!(faded(&app), 1.0);
        assert_eq!(*seen.borrow(), [true, false]);
    }
}

#[test]
fn an_element_with_only_on_press_takes_the_press() {
    let mut scene = Scene::new();
    let (seen, on_press) = recorder();
    let card = row().size(100.0, 40.0).on_press(on_press);
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    testing::pointer_down(&mut scene, 50.0, 20.0, false, 0.0);
    testing::pointer_up(&scene, 150.0, 150.0, 0.1);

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

    testing::pointer_down(&mut scene, 50.0, 20.0, true, 0.0);
    testing::pointer_move(50.0, 0.0, 0.02);
    testing::pointer_move(50.0, -30.0, 0.04);
    testing::pointer_up(&scene, 50.0, -30.0, 0.06);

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
    testing::pointer_down(&mut scene, 50.0, 150.0, true, 0.0);
    testing::pointer_move(50.0, 120.0, 0.01);
    testing::pointer_move(50.0, 40.0, 0.02);
    assert!(
        testing::pointer_up(&scene, 50.0, 40.0, 0.03).is_scrolling,
        "the list coasts"
    );
    assert!(testing::coast(0.01));
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(*seen.borrow(), [true, false], "the fling's own press");

    testing::pointer_down(&mut scene, 50.0, 100.0, true, 0.05);
    testing::pointer_up(&scene, 50.0, 100.0, 0.1);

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

    testing::pointer_down(&mut scene, 50.0, 20.0, false, 0.0);
    first.set(false);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    testing::pointer_up(&scene, 50.0, 20.0, 0.1);

    assert_eq!(taps.get(), 0, "the element pressed is gone");
}

#[test]
fn an_element_hears_of_presses_outside_of_it_before_what_is_there() {
    let told = Rc::new(RefCell::new(Vec::new()));
    let tell = |what: &'static str| {
        let told = Rc::clone(&told);
        move || told.borrow_mut().push(what)
    };
    let inside = row().size(40.0, 40.0).on_tap(tell("inside"));
    let menu = row().size(100.0, 40.0).child(inside);
    let button = row().size(100.0, 40.0).on_tap(tell("button"));
    let root = column()
        .fill()
        .child(menu.on_press_outside(tell("outside")))
        .child(button);
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let mut tap = |x: f32, y: f32| {
        testing::pointer_down(&mut scene, x, y, true, 0.0);
        testing::pointer_up(&scene, x, y, 0.1);
        told.take()
    };
    assert_eq!(tap(20.0, 20.0), ["inside"]);
    assert_eq!(tap(80.0, 20.0), [""; 0], "on the menu itself");
    assert_eq!(tap(50.0, 60.0), ["outside", "button"]);
    assert_eq!(tap(150.0, 150.0), ["outside"]);
}

#[test]
fn a_wheel_is_a_press_outside_once_for_each_run() {
    let presses = signal(0);
    let page = scroll().fill().child(row().size(200.0, 900.0));
    let menu = row().size(40.0, 40.0).absolute().top(0.0).left(0.0);
    let menu = menu.on_press_outside(move || presses.update(|presses| *presses += 1));
    let mut scene = Scene::new();
    let root = column().fill().child(page).child(menu);
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    for _ in 0..3 {
        scrolling::scroll_at(&scene, 100.0, 100.0, 0.0, 10.0);
    }
    assert_eq!(presses.get(), 1);
    scrolling::scroll_at(&scene, 20.0, 20.0, 0.0, 10.0);
    assert_eq!(presses.get(), 1, "over the menu");
}

#[test]
fn an_element_is_let_go_while_the_finger_is_beside_it() {
    let (heard, record) = recorder();
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        column().child(row().size(100.0, 40.0).on_press(record).on_tap(|| {}))
    });
    app.press([50.0, 20.0]);
    app.move_finger([52.0, 25.0], 0.05);
    assert_eq!(*heard.borrow(), [true]);
    app.move_finger([52.0, 60.0], 0.05);
    app.move_finger([52.0, 90.0], 0.05);
    assert_eq!(*heard.borrow(), [true, false]);
    app.move_finger([52.0, 30.0], 0.05);
    assert_eq!(*heard.borrow(), [true, false, true]);
    app.move_finger([52.0, 60.0], 0.05);
    app.lift();
    assert_eq!(*heard.borrow(), [true, false, true, false]);
}
