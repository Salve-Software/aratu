use std::cell::RefCell;
use std::rc::Rc;

use crate::{
    Element, Headless, PanAxis, Rgba, Role, Signal, column, row, scroll, signal, text, text_input,
};

type Log = Rc<RefCell<Vec<&'static str>>>;

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(300.0, 400.0, 1.0, root)
}

fn hears_all(log: &Log) -> Element {
    let tell = |what: &'static str| {
        let log = Rc::clone(log);
        move || log.borrow_mut().push(what)
    };
    let [tapped, twice, pressed, held, dragged] =
        ["tap", "double tap", "press", "hold", "drag"].map(tell);
    row()
        .size(100.0, 100.0)
        .accessibility_label("Card")
        .on_tap(tapped)
        .on_double_tap(move |_| twice())
        .on_press(move |_| pressed())
        .on_long_press(held)
        .on_pan(PanAxis::Horizontal, move |_| dragged())
}

fn use_it(app: &mut Headless) {
    app.tap("Card");
    app.tap("Card");
    app.hold("Card");
    app.drag([50.0, 50.0], [150.0, 50.0], 0.2);
    app.settle();
}

#[test]
fn what_is_disabled_hears_no_fingers_until_it_is_on_again() {
    let (is_sending, log) = (signal(true), Log::default());
    let card = hears_all(&log);
    let mut app = open(move || column().child(column().disabled(is_sending).child(card)));
    use_it(&mut app);
    assert!(log.borrow().is_empty(), "{:?}", log.borrow());
    assert!(app.find("Card").is_some_and(|card| card.state.disabled));
    is_sending.set(false);
    app.settle();
    use_it(&mut app);
    for what in ["tap", "double tap", "press", "hold", "drag"] {
        assert!(log.borrow().contains(&what), "{what}: {:?}", log.borrow());
    }
}

#[test]
fn what_is_off_for_less_than_a_frame_is_not_left_faded() {
    let is_off = signal(false);
    let mut app = open(move || {
        let card = row().size(100.0, 100.0).background(Rgba::BLACK);
        column().child(card.disabled(is_off))
    });
    is_off.set(true);
    is_off.set(false);
    app.settle();
    assert_eq!(app.picture().pixels()[..3], [0, 0, 0]);
}

#[test]
fn a_finger_that_is_down_as_it_is_turned_off_does_not_tap() {
    let (is_off, taps) = (signal(false), signal(0));
    let mut app = open(move || {
        let button = row().size(100.0, 100.0).disabled(is_off);
        column().child(button.on_tap(move || taps.update(|taps| *taps += 1)))
    });
    app.press([50.0, 50.0]);
    is_off.set(true);
    app.advance(0.05);
    app.lift();
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_tap_on_what_is_disabled_is_not_one_on_what_it_is_in() {
    let opened = signal(0);
    let mut app = open(move || {
        let bin = row().size(50.0, 50.0).on_tap(|| ()).disabled(true);
        let card = row().size(200.0, 50.0).child(bin);
        column().child(card.on_tap(move || opened.update(|opened| *opened += 1)))
    });
    app.tap_at(25.0, 25.0);
    assert_eq!(opened.get(), 0);
    app.tap_at(100.0, 25.0);
    assert_eq!(opened.get(), 1);
}

#[test]
fn a_page_scrolls_from_what_is_disabled_and_inside_of_it() {
    let rows = || (0..20).map(|at| text(format!("Row {at}")).height(60.0).shrink(0.0));
    for is_inside in [false, true] {
        let position = signal(0.0);
        let mut app = open(move || {
            let page = scroll().fill().position(position);
            if is_inside {
                column().fill().disabled(true).child(page.children(rows()))
            } else {
                page.child(column().shrink(0.0).disabled(true).children(rows()))
            }
        });
        app.drag([150.0, 300.0], [150.0, 100.0], 0.2);
        app.settle();
        assert!(position.get() > 150.0, "{}", position.get());
    }
}

struct Search {
    app: Headless,
    is_off: Signal<bool>,
    is_focused: Signal<bool>,
    words: Signal<String>,
}

fn search() -> Search {
    let (is_off, is_focused, words) = (signal(false), signal(false), signal(String::new()));
    let app = open(move || {
        let field = text_input(words).focused(is_focused).height(40.0);
        let field = field.accessibility_label("Search");
        column().child(column().disabled(is_off).child(field))
    });
    Search {
        app,
        is_off,
        is_focused,
        words,
    }
}

#[test]
fn a_field_that_is_turned_off_loses_the_focus() {
    let mut search = search();
    search.app.tap("Search");
    search.app.type_text("tide");
    assert!(search.is_focused.get());
    search.is_off.set(true);
    search.app.settle();
    assert!(!search.is_focused.get() && !search.app.is_keyboard_shown());
    assert_eq!(search.words.get(), "tide");
}

#[test]
fn nothing_gives_the_focus_to_a_field_that_is_off() {
    let mut search = search();
    search.is_off.set(true);
    search.app.tap("Search");
    assert!(!search.is_focused.get());
    search.is_focused.set(true);
    search.app.settle();
    assert!(!search.app.is_keyboard_shown() && !search.is_focused.get());
    search.is_off.set(false);
    search.app.tap("Search");
    assert!(search.is_focused.get());
    let field = search.app.find("Search");
    assert_eq!(field.map(|field| field.role), Some(Role::TextField));
}

fn faded(app: &Headless) -> f32 {
    let layers = app.scene().layers().iter();
    let opacities = layers.map(|layer| layer.placement().opacity);
    opacities.fold(1.0, f32::min)
}

#[test]
fn it_is_faded_over_its_own_opacity_whichever_was_said_first() {
    for is_last in [false, true] {
        let is_off = signal(false);
        let mut app = open(move || {
            let square = row().size(50.0, 50.0).child(text("A"));
            column().child(if is_last {
                square.opacity(0.5).disabled(is_off)
            } else {
                square.disabled(is_off).opacity(0.5)
            })
        });
        app.settle();
        assert_eq!(faded(&app), 0.5);
        is_off.set(true);
        app.advance(0.1);
        assert!((0.23..0.49).contains(&faded(&app)), "{}", faded(&app));
        app.settle();
        assert_eq!(faded(&app), 0.225);
    }
}

#[test]
fn one_that_is_off_from_the_start_is_faded_at_once() {
    let app = open(|| column().child(text("Send").disabled(true)));
    assert_eq!(faded(&app), 0.45);
    let app = open(|| column().child(text("Send").disabled(false)));
    assert_eq!(faded(&app), 1.0);
}

#[test]
fn it_is_off_while_any_that_is_said_of_it_is() {
    let [is_empty, is_sending] = [signal(true), signal(false)];
    let mut app = open(move || {
        let send = text("Send").on_tap(|| ()).disabled(is_empty);
        column().child(send.disabled(is_sending))
    });
    let mut is_off = |empty: bool, sending: bool| {
        is_empty.set(empty);
        is_sending.set(sending);
        app.settle();
        app.find("Send").is_some_and(|send| send.state.disabled)
    };
    assert!(is_off(true, false) && is_off(false, true) && is_off(true, true));
    assert!(!is_off(false, false));
}
