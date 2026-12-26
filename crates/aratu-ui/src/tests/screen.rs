//! What an app asks of the shell that calls it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, Pointer, View, Waker};

use crate::host::access;
use crate::screen::ScreenApp;
use crate::{Element, after, column, row, scroll, show, signal, text};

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
    let mut phone = Phone {
        driver: Driver::new(app, VIEW, Waker::new(|| {})),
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
