use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use super::marks::shown;
use crate::{
    Element, Headless, Image, ImageSource, NativeView, Rgba, Signal, Stack, after, code_version,
    column, context, image, list, native, on_back, on_cleanup, provide, row, saved, scroll, show,
    signal, stack, text, text_input,
};

fn busy_screen(title: &'static str, name: Signal<String>) -> Element {
    let position = signal(0.0);
    on_back(|| true, || {});
    column()
        .fill()
        .child(text(title))
        .child(text_input(name).placeholder("Your name").padding(8.0))
        .child(native(NativeView::default()).size(20.0, 20.0))
        .child(image(pixels()).size(20.0, 20.0))
        .child(
            list(1_000, 40.0, |index| {
                text(move || format!("Row {}", index.get()))
            })
            .grow(1.0)
            .position(position)
            .scroll_indicator(Rgba::BLACK),
        )
}

fn pixels() -> ImageSource {
    ImageSource::Pixels(Image::new(1, 1, vec![255; 4]).expect("a pixel"))
}

fn app_with(root: impl FnOnce() -> Element + 'static) -> Headless {
    Headless::new(400.0, 800.0, 2.0, root)
}

#[test]
fn another_root_looks_as_if_it_was_the_first() {
    let saved_name = || saved("name", String::new());
    let mut app = app_with(move || busy_screen("Before", saved_name()));
    app.tap("Your name");
    app.type_text("Ana");
    app.drag([200.0, 700.0], [200.0, 300.0], 0.1);
    app.settle();
    app.restart(move || busy_screen("After", saved_name()));
    app.settle();
    assert_eq!(app.read()[0], "After");

    let reloaded = shown(app.scene());
    drop(app);
    let fresh = app_with(|| busy_screen("After", signal("Ana".into())));
    assert!(reloaded == shown(fresh.scene()));
}

#[test]
fn saved_values_and_open_screens_survive_a_restart() {
    fn app() -> Element {
        let screens = Stack::saved("screens", 0);
        stack(screens, move |screen| {
            let label = format!("Screen {screen}");
            row()
                .padding(20.0)
                .on_tap(move || screens.push(screen + 1))
                .child(text(label))
        })
    }
    let mut running = app_with(app);
    running.tap("Screen 0");
    running.settle();
    running.tap("Screen 1");
    running.settle();

    running.restart(app);
    assert_eq!(running.read(), ["Screen 2"]);
    assert!(running.go_back());
    running.settle();
    assert_eq!(running.read(), ["Screen 1"]);
}

#[test]
fn what_the_root_provides_reaches_what_is_mounted_later() {
    #[derive(Clone, Copy)]
    struct Name(&'static str);
    fn app(name: &'static str, is_open: Signal<bool>) -> Element {
        provide(Name(name));
        let greeting = || text(context::<Name>().map_or("nobody", |name| name.0));
        column().child(show(move || is_open.get(), greeting))
    }
    let is_open = signal(false);
    let mut running = app_with(move || app("Ana", is_open));
    is_open.set(true);
    running.settle();
    assert_eq!(running.read(), ["Ana"]);
    running.restart(move || app("Caio", is_open));
    assert_eq!(running.read(), ["Caio"]);
}

#[test]
fn the_previous_root_ends_with_its_timers_and_cleanups() {
    let (cleaned, fired) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let root = {
        let (cleaned, fired) = (Rc::clone(&cleaned), Rc::clone(&fired));
        move || {
            on_cleanup(move || cleaned.set(cleaned.get() + 1));
            after(Duration::from_secs(1), move || fired.set(fired.get() + 1));
            text("Before")
        }
    };
    let mut app = app_with(root);
    app.restart(|| text("After"));
    app.advance(2.0);
    assert_eq!((cleaned.get(), fired.get()), (1, 0));
}

#[test]
fn a_root_that_panics_when_it_is_built_leaves_the_previous_one() {
    let count = signal(0);
    let mut app = app_with(move || {
        row()
            .padding(20.0)
            .on_tap(move || count.update(|count| *count += 1))
            .child(text(move || format!("{} taps", count.get())))
    });
    let result = app.replace_root(|| panic!("a mistake in the new version"));
    assert_eq!(result, Err("a mistake in the new version".into()));
    app.tap("0 taps");
    assert_eq!(app.read(), ["1 taps"]);
}

#[test]
fn each_version_of_the_code_has_its_own_number() {
    let mut app = app_with(|| text("Before"));
    let first = code_version();
    let failed = Rc::new(Cell::new(first));
    let number = Rc::clone(&failed);
    let result = app.replace_root(move || {
        number.set(code_version());
        panic!("a mistake in the new version")
    });
    assert!(result.is_err());
    assert_ne!(failed.get(), first);
    assert_eq!(code_version(), first);
    app.restart(|| text("After"));
    assert!(![first, failed.get()].contains(&code_version()));
}

#[test]
fn a_root_that_panics_when_it_is_mounted_shows_the_message() {
    let mut app = app_with(|| text("Before"));
    let result = app.replace_root(|| scroll().child(text(|| -> String { panic!("no title") })));
    assert_eq!(result, Err("no title".into()));
    assert_eq!(app.read(), ["no title"]);
    app.restart(|| text("After"));
    assert_eq!(app.read(), ["After"]);
}
