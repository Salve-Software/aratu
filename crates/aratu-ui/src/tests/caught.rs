//! Fingers that go down on a list that still scrolls by itself.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::Pointer;

use crate::host::flush::flush;
use crate::host::gestures::{finger_down, finger_move};
use crate::{
    Element, Headless, PanAxis, PanPhase, Signal, Touch, TouchHolder, TouchPhase,
    horizontal_scroll, mount, row, scroll, signal,
};

struct Feed {
    app: Headless,
    position: Signal<f64>,
}

impl Feed {
    fn scrolling(rows: impl FnOnce(Element) -> Element + 'static) -> Self {
        let position = signal(0.0);
        let mut app = Headless::new(200.0, 300.0, 1.0, move || {
            let rows = rows(row().size(200.0, 9_000.0).shrink(0.0));
            scroll().fill().position(position).child(rows)
        });
        app.drag([100.0, 250.0], [100.0, 150.0], 0.05);
        let before = position.get();
        app.advance(0.05);
        assert!(position.get() > before + 10.0, "it goes on by itself");
        Self { app, position }
    }
}

#[test]
fn a_list_that_is_stopped_follows_the_finger_from_its_first_point() {
    let mut feed = Feed::scrolling(|rows| rows);
    feed.app.press([100.0, 150.0]);
    let stopped = feed.position.get();
    feed.app.advance(0.2);
    assert_eq!(feed.position.get(), stopped, "it stays under the finger");
    feed.app.move_finger([100.0, 147.0], 0.1);
    assert_eq!(feed.position.get(), stopped + 3.0);
    feed.app.move_finger([100.0, 120.0], 0.3);
    assert_eq!(feed.position.get(), stopped + 30.0, "nothing is lost");
    feed.app.advance(0.2);
    feed.app.lift();
    feed.app.advance(0.5);
    assert_eq!(feed.position.get(), stopped + 30.0);
}

#[test]
fn what_is_in_a_list_does_not_get_the_finger_that_stops_it() {
    let (taps, takes) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
    let told: Rc<RefCell<Vec<(TouchPhase, TouchHolder)>>> = Rc::default();
    let (count, wants) = (Rc::clone(&taps), Rc::clone(&takes));
    let heard = Rc::clone(&told);
    let button = move |rows: Element| {
        rows.on_tap(move || count.set(count.get() + 1))
            .on_touch_within(move |touch: Touch| {
                heard.borrow_mut().push((touch.phase, touch.holder));
                wants.get()
            })
    };
    let mut feed = Feed::scrolling(button);
    told.borrow_mut().clear();
    takes.set(true);
    feed.app.tap_at(100.0, 150.0);
    let stopped = feed.position.get();
    feed.app.advance(0.5);
    assert_eq!((feed.position.get(), taps.get()), (stopped, 0));
    let other = TouchHolder::Other;
    let only_told = [(TouchPhase::Began, other), (TouchPhase::Ended, other)];
    assert_eq!(std::mem::take(&mut *told.borrow_mut()), only_told);

    feed.app.tap_at(100.0, 150.0);
    let taken = [
        (TouchPhase::Began, TouchHolder::Nobody),
        (TouchPhase::Ended, TouchHolder::Own),
    ];
    assert_eq!(*told.borrow(), taken);
}

#[test]
fn a_canvas_in_a_list_draws_nothing_with_the_finger_that_stops_it() {
    let touches = Rc::new(Cell::new(0));
    let drawn = Rc::clone(&touches);
    let position = signal(0.0);
    let mut app = Headless::new(200.0, 300.0, 1.0, move || {
        let plain = row().size(200.0, 400.0).shrink(0.0);
        let canvas = row().size(200.0, 9_000.0).shrink(0.0);
        let canvas = canvas.on_touch(move |_| drawn.set(drawn.get() + 1));
        let list = scroll().fill().position(position);
        list.child(plain).child(canvas)
    });
    app.drag([100.0, 290.0], [100.0, 10.0], 0.05);
    while position.get() < 420.0 {
        app.advance(0.01);
    }
    app.tap_at(100.0, 150.0);
    let stopped = position.get();
    app.advance(0.5);
    assert_eq!((position.get(), touches.get()), (stopped, 0));
    app.tap_at(100.0, 150.0);
    assert_eq!(touches.get(), 2, "it began and ended");
}

#[test]
fn a_finger_that_stops_a_list_may_go_across_it() {
    let swiped = signal(0.0_f32);
    let mut feed = Feed::scrolling(move |rows| {
        rows.on_pan(PanAxis::Horizontal, move |pan| {
            if pan.phase == PanPhase::Moved {
                swiped.set(pan.by[0]);
            }
        })
    });
    feed.app.press([100.0, 150.0]);
    let stopped = feed.position.get();
    feed.app.move_finger([160.0, 150.0], 0.2);
    assert!(swiped.get() > 40.0, "{}", swiped.get());
    feed.app.move_finger([160.0, 100.0], 0.2);
    assert_eq!(feed.position.get(), stopped);
    feed.app.lift();
}

#[test]
fn a_carousel_that_is_stopped_between_two_pages_goes_to_one() {
    let position = signal(0.0);
    let mut app = Headless::new(400.0, 300.0, 1.0, move || {
        let page = |_| row().size(400.0, 300.0).shrink(0.0);
        let pages = horizontal_scroll().paged().position(position).fill();
        pages.children((0..5).map(page))
    });
    app.drag([300.0, 150.0], [260.0, 150.0], 0.05);
    app.advance(0.04);
    assert!(
        (50.0..350.0).contains(&position.get()),
        "{}",
        position.get()
    );
    app.press([200.0, 150.0]);
    app.advance(0.2);
    app.lift();
    app.settle();
    assert_eq!(position.get() % 400.0, 0.0, "it is at {}", position.get());
}

#[test]
fn two_fingers_pinch_what_is_in_a_list_that_one_of_them_stopped() {
    let scale = signal(1.0_f32);
    let mut feed = Feed::scrolling(move |rows| rows.on_pinch(move |pinch| scale.set(pinch.scale)));
    let before = feed.position.get();
    feed.app.pinch([100.0, 150.0], [50.0, 150.0], 0.0, 0.2);
    assert!(scale.get() > 2.0, "{}", scale.get());
    assert!(feed.position.get() - before < 5.0, "the list did not go on");
}

#[test]
fn a_second_finger_does_not_pull_a_list_twice() {
    let position = signal(0.0);
    let mut scene = Scene::new();
    let rows = row().size(200.0, 9_000.0).shrink(0.0);
    let list = scroll().fill().overscroll(true).position(position);
    mount(&mut scene, list.child(rows), 200.0, 300.0, 1.0);
    let [one, other] = [0, 1].map(Pointer::Touch);
    finger_down(&mut scene, one, [50.0, 100.0], 0.0);
    finger_move(one, [50.0, 120.0], 0.01);
    finger_move(one, [50.0, 180.0], 0.02);
    finger_down(&mut scene, other, [150.0, 290.0], 0.03);
    finger_move(other, [150.0, 270.0], 0.04);
    finger_move(other, [150.0, 90.0], 0.05);
    flush(&mut scene, 200.0, 300.0, 1.0);
    assert_eq!(position.get(), 0.0, "the first finger still pulls it down");
}
