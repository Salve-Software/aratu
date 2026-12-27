use aratu_scene::Scene;

use super::press;
use crate::host::keyboard::KeyboardRequest;
use crate::host::wishes::take_requests;
use crate::host::{flush, mounting, testing, text_input};
use crate::{
    Element, Signal, batch, column, hide_keyboard, mount, show, show_keyboard, signal, text_input,
};

fn named(value: &str, focused: Signal<bool>) -> Element {
    text_input(signal(value.to_owned()))
        .font_size(16.0)
        .size(200.0, 40.0)
        .focused(focused)
}

fn focused() -> Option<(String, usize)> {
    let state = text_input::text_input()?.state;
    Some((state.text, state.cursor))
}

#[test]
fn a_signal_gives_the_focus_and_follows_it() {
    let mut scene = Scene::new();
    let (first, second) = (signal(false), signal(true));
    let screen = column()
        .fill()
        .child(named("one", first))
        .child(named("three", second));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    let signals = || (first.get(), second.get());
    assert_eq!(focused(), Some(("three".into(), 5)));
    assert_eq!(take_requests().keyboard, Some(KeyboardRequest::Show));
    assert_eq!(take_requests().keyboard, None);

    press(&mut scene, 100.0, 20.0);
    assert_eq!(focused().map(|(text, _)| text), Some("one".into()));
    assert_eq!(signals(), (true, false));
    assert_eq!(
        take_requests().keyboard,
        None,
        "a touch asks for the keyboard itself"
    );

    press(&mut scene, 100.0, 150.0);
    assert_eq!((focused(), signals()), (None, (false, false)));

    batch(|| {
        first.set(true);
        second.set(true);
    });
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), Some(("three".into(), 5)));
    assert_eq!(signals(), (false, true), "one field has it");

    second.set(false);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!((focused(), signals()), (None, (false, false)));
}

#[test]
fn a_field_keeps_its_focus_and_caret_while_the_keyboard_is_hidden() {
    let mut scene = Scene::new();
    let is_focused = signal(false);
    let screen = column().fill().child(named("three", is_focused));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    press(&mut scene, 1.0, 20.0);
    let before = focused();
    assert_eq!(before, Some(("three".into(), 0)));

    hide_keyboard();
    assert_eq!(take_requests().keyboard, Some(KeyboardRequest::Hide));
    assert_eq!((focused(), is_focused.get()), (before, true));
    text_input::type_text("thirty-");
    assert_eq!(focused(), Some(("thirty-three".into(), 7)));
    assert_eq!(take_requests().keyboard, None, "it stays hidden");
    assert!(testing::press(&mut scene, 1.0, 20.0), "a touch shows it");

    hide_keyboard();
    show_keyboard();
    assert_eq!(take_requests().keyboard, Some(KeyboardRequest::Show));
}

#[test]
fn no_keyboard_is_hidden_when_no_field_has_the_focus() {
    let mut scene = Scene::new();
    let is_focused = signal(true);
    let screen = column().fill().child(named("one", is_focused));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    is_focused.set(false);
    hide_keyboard();
    assert_eq!(take_requests().keyboard, None);
}

#[test]
fn no_keyboard_is_shown_for_a_field_that_left_since() {
    let mut scene = Scene::new();
    let is_there = signal(true);
    let screen = column().child(show(is_there, || named("one", signal(true))));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    assert_eq!(take_requests().keyboard, Some(KeyboardRequest::Show));
    show_keyboard();
    is_there.set(false);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(take_requests().keyboard, None);
}

#[test]
fn a_field_that_goes_tells_that_it_had_the_focus() {
    let mut scene = Scene::new();
    let (open, outer) = (signal(true), signal(true));
    let screen = column()
        .fill()
        .child(show(move || open.get(), move || named("outer", outer)));
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    assert!(focused().is_some());
    open.set(false);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!((focused(), outer.get()), (None, false));

    open.set(true);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), None, "it comes back without it");

    let open = signal(true);
    let screen = column()
        .fill()
        .child(show(move || open.get(), || named("own", signal(true))));
    mounting::reset();
    let mut scene = Scene::new();
    mount(&mut scene, screen, 400.0, 200.0, 1.0);
    assert!(focused().is_some());
    open.set(false);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(focused(), None, "a signal of its own goes with it");
}
