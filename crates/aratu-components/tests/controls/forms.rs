use aratu_components::{Form, TextField, button, form, text_field};
use aratu_ui::{Element, Headless, Keyboard, Signal, column, signal};

use crate::Done;
use crate::phone::{USUAL, open};

const NO_TITLE: &str = "A book has a title";
const NO_NUMBER: &str = "A number above zero";

fn title(form: Form, title: Signal<String>) -> TextField {
    let problem = |title: &str| title.trim().is_empty().then_some(NO_TITLE);
    text_field(title).label("Title").check(form, problem)
}

fn pages(form: Form, pages: Signal<String>) -> TextField {
    let problem = |pages: &str| match pages.trim().parse::<u32>() {
        Ok(1..) => None,
        _ => Some(NO_NUMBER.to_owned()),
    };
    let field = text_field(pages).label("Pages").keyboard(Keyboard::Number);
    field.check(form, problem)
}

fn save(form: Form, saved: Done) -> impl Into<Element> {
    let save = saved.tell("saved");
    button("Save").on_tap(move || {
        if form.check() {
            save();
        }
    })
}

fn has(app: &Headless, words: &str) -> bool {
    app.read().iter().any(|line| line == words)
}

fn told(app: &Headless) -> [bool; 2] {
    [has(app, NO_TITLE), has(app, NO_NUMBER)]
}

#[test]
fn a_form_tells_all_that_is_wrong_and_goes_to_the_first_field_that_is() {
    let [name, count] = [signal(String::new()), signal(String::new())];
    let saved = Done::new();
    let mut app = open(USUAL, move || {
        let form = form();
        column()
            .padding(16.0)
            .child(title(form, name))
            .child(pages(form, count))
            .child(save(form, saved))
    });
    assert_eq!(told(&app), [false, false], "before it was checked");
    app.tap("Save");
    app.settle();
    assert_eq!((told(&app), saved.get().len()), ([true, true], 0));
    app.type_text("Curlew");
    app.settle();
    assert_eq!((name.get(), told(&app)), ("Curlew".into(), [false, true]));
    app.tap("Save");
    app.type_text("340");
    app.settle();
    assert_eq!((count.get(), told(&app)), ("340".into(), [false, false]));
    app.tap("Save");
    assert_eq!(saved.get(), ["saved"]);
}

#[test]
fn a_field_tells_what_is_wrong_once_it_was_left_with_a_text() {
    let [name, count] = [signal(String::new()), signal(String::new())];
    let mut app = open(USUAL, move || {
        let form = form();
        column()
            .padding(16.0)
            .child(title(form, name))
            .child(pages(form, count))
    });
    app.tap("Pages");
    app.type_text("many");
    app.settle();
    assert_eq!(told(&app), [false, false], "while it is written in");
    app.tap("Title");
    app.settle();
    assert_eq!(told(&app), [false, true]);
    app.tap("Pages");
    app.settle();
    assert_eq!(told(&app), [false, true], "the title was left empty");
}

#[test]
fn a_field_that_is_gone_is_not_checked() {
    let (name, has_field, saved) = (signal(String::new()), signal(true), Done::new());
    let mut app = open(USUAL, move || {
        let form = form();
        let field = move || Element::from(title(form, name));
        column()
            .padding(16.0)
            .child(aratu_ui::show(has_field, field))
            .child(save(form, saved))
    });
    app.tap("Save");
    assert!(saved.get().is_empty());
    has_field.set(false);
    app.settle();
    app.tap("Save");
    assert_eq!(saved.get(), ["saved"]);
}

#[test]
fn a_field_that_is_disabled_is_not_checked() {
    let (name, has_no_title, saved) = (signal(String::new()), signal(false), Done::new());
    let mut app = open(USUAL, move || {
        let form = form();
        column()
            .padding(16.0)
            .child(title(form, name).disabled(has_no_title))
            .child(save(form, saved))
    });
    app.tap("Save");
    app.settle();
    assert_eq!((has(&app, NO_TITLE), saved.get().len()), (true, 0));
    has_no_title.set(true);
    app.settle();
    assert!(!has(&app, NO_TITLE));
    app.tap("Save");
    assert_eq!(saved.get(), ["saved"]);
}
