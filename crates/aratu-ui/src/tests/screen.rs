//! What an app asks of the shell that calls it.

use std::time::{Duration, Instant};

use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, Pointer, View, Waker};

use crate::host::access;
use crate::screen::ScreenApp;
use crate::{Element, after, column, signal, text};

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

fn start(root: impl FnOnce() -> Element + 'static) -> Driver<impl App> {
    let app = ScreenApp::new(Box::new(root), None, |_| false);
    let mut driver = Driver::new(app, VIEW, Waker::new(|| {}));
    while driver.frame() {}
    driver
}

fn read() -> Vec<String> {
    let elements = access::elements().into_iter();
    elements.map(|element| element.label).collect()
}

fn tap(app: &mut Driver<impl App>, x: f32, y: f32) -> bool {
    let pointer = Pointer::Touch(0);
    app.input(Input::Down { x, y, pointer });
    app.input(Input::Up { x, y, pointer })
}

#[test]
fn an_app_asks_for_a_frame_when_it_changes_and_then_rests() {
    let count = signal(0);
    let mut app = start(move || {
        let label = text(move || format!("{} taps", count.get()));
        let count_one = move || count.update(|count| *count += 1);
        column().fill().on_tap(count_one).child(label)
    });
    assert!(!app.input(Input::Woken), "nothing changed");
    assert!(tap(&mut app, 100.0, 100.0));
    assert!(!app.frame(), "one is enough");
    assert_eq!(read(), ["1 taps"]);
    assert!(!app.input(Input::Woken));
}

#[test]
fn an_app_asks_to_be_called_when_a_timer_is_due() {
    let mut app = start(|| column().fill());
    assert_eq!(app.take_next_call(), None);
    let before = Instant::now();
    after(Duration::from_secs(5), || ());
    app.input(Input::Woken);
    let due = app.take_next_call().expect("the timer");
    assert!(due >= before + Duration::from_secs(5));
}
