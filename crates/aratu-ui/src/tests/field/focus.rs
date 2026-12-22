use aratu_scene::Scene;

use super::press;
use crate::host::{flush, mounting, text_input};
use crate::{Element, Signal, batch, column, mount, show, signal, text_input};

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
    assert!(text_input::take_keyboard_request() && !text_input::take_keyboard_request());

    press(&mut scene, 100.0, 20.0);
    assert_eq!(focused().map(|(text, _)| text), Some("one".into()));
    assert_eq!(signals(), (true, false));
    assert!(
        !text_input::take_keyboard_request(),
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
