//! What an app asks of the shell that calls it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, Pointer, View, Waker};

use crate::host::{access, testing};
use crate::screen::ScreenApp;
use crate::{
    Curve, Element, Node, Rgba, after, animate, animate_by, column, element_ref, on_back, row,
    scroll, show, signal, text,
};

const VIEW: View = View {
    width: 200.0,
    height: 300.0,
    scale: 2.0,
    safe_area: Insets::all(0.0),
    bottom_bar: 0.0,
    appearance: Appearance::Light,
    text_scale: 1.0,
    drawn_ahead: [0.0, 0.0],
};

struct Phone<A> {
    driver: Driver<A>,
    wakes: Arc<AtomicUsize>,
}

fn start(root: impl FnOnce() -> Element + 'static) -> Phone<impl App> {
    start_with(root, || ())
}

fn start_with(
    root: impl FnOnce() -> Element + 'static,
    mut before_frame: impl FnMut() + 'static,
) -> Phone<impl App> {
    let on_frame = move |_| {
        before_frame();
        false
    };
    let app = ScreenApp::new(Box::new(root), None, on_frame);
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&wakes);
    let waker = Waker::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    let mut phone = Phone {
        driver: Driver::new(app, VIEW, waker),
        wakes,
    };
    phone.draw();
    phone
}

impl<A: App> Phone<A> {
    fn draw(&mut self) {
        while self.driver.frame() {}
    }

    fn tap(&mut self, x: f32, y: f32) -> bool {
        let pointer = Pointer::Touch(0);
        self.driver.input(Input::Down { x, y, pointer });
        self.driver.input(Input::Up { x, y, pointer })
    }

    fn times_woken(&self) -> usize {
        self.wakes.swap(0, Ordering::Relaxed)
    }
}

fn read() -> Vec<String> {
    let elements = access::elements().into_iter();
    elements.map(|element| element.label).collect()
}

#[test]
fn an_app_asks_for_a_frame_when_it_changes_and_then_rests() {
    let count = signal(0);
    let mut phone = start(move || {
        let label = text(move || format!("{} taps", count.get()));
        let count_one = move || count.update(|count| *count += 1);
        column().fill().on_tap(count_one).child(label)
    });
    assert!(!phone.driver.input(Input::Woken), "nothing changed");
    assert!(phone.tap(100.0, 100.0));
    assert!(!phone.driver.frame(), "one is enough");
    assert_eq!(read(), ["1 taps"]);
    assert!(!phone.driver.input(Input::Woken));
    assert_eq!(phone.times_woken(), 0);
}

#[test]
fn an_app_asks_to_be_called_when_a_timer_is_due() {
    let mut phone = start(|| column().fill());
    assert_eq!(phone.driver.take_next_call(), None);
    let before = Instant::now();
    after(Duration::from_secs(5), || ());
    phone.driver.input(Input::Woken);
    let due = phone.driver.take_next_call().expect("the timer");
    assert!(due >= before + Duration::from_secs(5));
}

#[test]
fn what_changes_at_the_end_of_a_frame_is_drawn_with_it() {
    let (at, is_long, is_cut) = (signal(0.0), signal(true), Rc::new(Cell::new(false)));
    let root = move || {
        let rows = show(move || is_long.get(), || row().height(2_000.0).shrink(0.0));
        let page = scroll().height(300.0).position(at).child(rows);
        let button = show(move || at.get() > 100.0, || text("To the top"));
        column().fill().child(page).child(button)
    };
    let cut = Rc::clone(&is_cut);
    let mut phone = start_with(root, move || is_long.set(!cut.get()));
    at.set(500.0);
    phone.driver.input(Input::Woken);
    phone.draw();
    assert_eq!(read(), ["", "To the top"]);
    is_cut.set(true);
    phone.driver.frame();
    assert_eq!((at.get(), read()), (0.0, vec![]));
}

#[test]
fn what_changes_between_calls_wakes_the_app_once() {
    let count = signal(0);
    let mut phone = start(move || column().fill().child(text(move || count.get().to_string())));
    for shown in 1..3 {
        count.set(shown);
        count.set(shown * 10);
        assert_eq!(phone.times_woken(), 1, "once for both");
        assert!(phone.driver.input(Input::Woken), "it needs a frame");
        phone.draw();
        assert_eq!(read(), [(shown * 10).to_string()]);
    }
    assert_eq!(phone.times_woken(), 0);
}

#[test]
fn whatever_changes_between_calls_wakes_the_app() {
    let (place, width) = (element_ref(), signal(10.0));
    let position = signal(0.0);
    let mut phone = start(move || {
        let bar = row().offset(move || [width.get(), 0.0]).height(10.0);
        let page = scroll()
            .height(100.0)
            .position(position)
            .child(row().height(900.0).shrink(0.0));
        column().fill().reference(place).child(bar).child(page)
    });
    let screen = place.node().expect("it is mounted");
    let added = Node::new(row().size(10.0, 10.0));
    let mut expect_wake = |what: &str, change: &mut dyn FnMut()| {
        phone.draw();
        phone.times_woken();
        change();
        assert_eq!(phone.times_woken(), 1, "{what}");
        phone.driver.input(Input::Woken);
    };
    expect_wake("a node that is added", &mut || screen.append(added));
    expect_wake("a node that is painted", &mut || {
        added.set_background(Rgba::BLACK);
    });
    expect_wake("a scroll", &mut || position.set(50.0));
    expect_wake("an animation", &mut || animate(width, 90.0, 0.01));
    let slow = animate_by(width, 10.0, (5.0, Curve::LINEAR));
    slow.pause();
    expect_wake("an animation that goes on", &mut || slow.resume());
    slow.finish();
    expect_wake("a timer", &mut || {
        after(Duration::from_secs(5), || ());
    });
    expect_wake("a way back", &mut || on_back(true, || ()));
    expect_wake("a node that is removed", &mut || added.remove());
}

#[test]
fn what_shows_nothing_new_lets_the_app_sleep() {
    let (hidden, place) = (signal(0), element_ref());
    let phone = start(move || {
        let line = text("a line").reference(place);
        column().fill().child(line)
    });
    hidden.set(1);
    assert!(place.frame().is_some());
    assert_eq!(read(), ["a line"]);
    assert_eq!(phone.times_woken(), 0);
    assert!(testing::rests());
}
