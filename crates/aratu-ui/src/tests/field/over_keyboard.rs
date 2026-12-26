use aratu_shell::{Insets, Key, Modifiers};

use crate::{Element, Headless, column, row, safe_area, scroll, show, signal, text, text_input};

const KEYBOARD: f32 = 300.0;

fn labeled(name: &str, has_error: impl Fn() -> bool + 'static) -> Element {
    let field = text_input(signal(String::new())).accessibility_label(name);
    column()
        .shrink(0.0)
        .child(text(format!("{name}:")).height(20.0))
        .child(field.height(40.0))
        .child(show(has_error, || text("What is wrong").height(20.0)))
}

fn keyboard(app: &mut Headless, height: f32) {
    app.set_safe_area(Insets {
        bottom: height,
        ..Insets::default()
    });
}

fn ends(app: &Headless, label: &str) -> [f32; 2] {
    let [_, top, _, height] = app
        .find(label)
        .unwrap_or_else(|| panic!("no {label}"))
        .frame;
    [top, top + height]
}

#[test]
fn a_field_comes_over_the_keyboard_with_its_label_and_its_error() {
    let has_error = signal(false);
    let mut app = Headless::new(300.0, 600.0, 1.0, move || {
        let title = labeled("Title", || false);
        let pages = labeled("Pages", move || has_error.get());
        let room = || row().height(260.0).shrink(0.0);
        let form = [room(), title, room(), pages, room()];
        let form = scroll().flex(1.0).content_insets(safe_area).children(form);
        column().fill().child(form)
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    let edge = 600.0 - KEYBOARD;
    assert_eq!(ends(&app, "Title:"), [edge - 8.0 - 60.0, edge - 8.0 - 40.0]);

    app.press_key(Key::Enter, Modifiers::default());
    app.settle();
    assert_eq!(ends(&app, "Pages")[1], edge - 8.0);
    has_error.set(true);
    app.settle();
    assert_eq!(ends(&app, "What is wrong")[1], edge - 8.0, "it makes room");
    assert_eq!(ends(&app, "Pages")[1], edge - 8.0 - 20.0);
}

#[test]
fn a_field_that_is_shown_later_comes_with_its_label_too() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let room = |height| row().height(height).shrink(0.0);
        let title = show(true, || labeled("Title", || false));
        let form = [room(400.0), title, room(900.0)];
        column().fill().child(scroll().flex(1.0).children(form))
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    assert_eq!(ends(&app, "Title:")[0], 600.0 - KEYBOARD - 8.0 - 60.0);
    assert_eq!(ends(&app, "Title")[1], 600.0 - KEYBOARD - 8.0);
}

#[test]
fn what_is_scrolled_away_by_hand_stays_there_while_the_caret_is_seen() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let room = |height| row().height(height).shrink(0.0);
        let form = [room(300.0), labeled("Title", || false), room(900.0)];
        column().fill().child(scroll().flex(1.0).children(form))
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    app.drag([150.0, 100.0], [150.0, 60.0], 0.3);
    app.settle();
    let by_hand = ends(&app, "Title")[0];
    app.type_text("Dune");
    app.settle();
    assert_eq!(ends(&app, "Title")[0], by_hand);
}

#[test]
fn a_form_that_does_not_fit_over_the_keyboard_shows_the_line_of_the_caret() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let text_above = text("A long story").height(400.0).shrink(0.0);
        let field = text_input(signal(String::new())).accessibility_label("Answer");
        let page = [
            text_above,
            field.height(40.0),
            row().height(400.0).shrink(0.0),
        ];
        column().fill().child(scroll().flex(1.0).children(page))
    });
    app.tap("Answer");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    let [top, bottom] = ends(&app, "Answer");
    assert!(
        top > 200.0 && bottom <= 600.0 - KEYBOARD,
        "{top} to {bottom}"
    );
}
