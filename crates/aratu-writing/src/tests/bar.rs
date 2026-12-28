//! The bar over the keyboard, tapped as somebody writes.

use std::cell::Cell;
use std::rc::Rc;

use aratu_components::page;
use aratu_ui::{Element, Headless, Key, Modifiers};

use crate::{Editor, RichText, format_bar, rich_area};

fn open(markdown: &str) -> (Headless, Editor) {
    let kept = Rc::new(Cell::new(None));
    let (keep, text) = (Rc::clone(&kept), RichText::from_markdown(markdown));
    let mut app = Headless::new(800.0, 844.0, 1.0, move || {
        let editor = Editor::new(text);
        keep.set(Some(editor));
        let area = rich_area(editor).accessibility_label("Body");
        Element::from(page("Note").child(area).footer(format_bar(editor)))
    });
    app.settle();
    app.tap("Body");
    app.press_key(
        Key::Down,
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    );
    (app, kept.get().expect("an editor"))
}

fn is_on(app: &Headless, button: &str) -> bool {
    app.find(button).expect("a button").state.selected
}

fn markdown(editor: Editor) -> String {
    editor.text().to_markdown()
}

#[test]
fn a_button_changes_what_is_typed_next_and_the_keyboard_stays() {
    let (mut app, editor) = open("One");
    app.type_text(" ");
    app.tap("Bold");
    assert!(is_on(&app, "Bold") && !is_on(&app, "Italic"));
    app.type_text("two");
    app.tap("Bold");
    app.tap("Italic");
    app.type_text(" three");
    assert_eq!(markdown(editor), "One **two** *three*");
    assert!(app.is_keyboard_shown());
    app.press_key(Key::Left, Modifiers::default());
    assert!(is_on(&app, "Italic"), "it says how the letters there are");
}

#[test]
fn a_heading_gets_smaller_with_each_tap_until_it_is_none() {
    let (mut app, editor) = open("Trip");
    let mut seen = Vec::new();
    for _ in 0..4 {
        app.tap("Heading");
        seen.push((markdown(editor), is_on(&app, "Heading")));
    }
    let said = [
        ("# Trip", true),
        ("## Trip", true),
        ("### Trip", true),
        ("Trip", false),
    ];
    assert_eq!(seen, said.map(|(text, is_on)| (text.to_owned(), is_on)));
}

#[test]
fn only_an_item_goes_deeper_and_only_what_was_done_is_undone() {
    let (mut app, editor) = open("one\ntwo");
    let is_off = |app: &Headless, button: &str| app.find(button).expect("a button").state.disabled;
    for button in ["Undo", "Redo", "Increase indent", "Decrease indent"] {
        assert!(is_off(&app, button), "{button}");
    }
    app.press_key(
        Key::Character('a'),
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    );
    app.tap("Numbered list");
    assert_eq!(markdown(editor), "1. one\n2. two");
    app.tap("Checklist");
    assert_eq!(markdown(editor), "- [ ] one\n- [ ] two");
    app.press_key(Key::Down, Modifiers::default());
    app.tap("Increase indent");
    assert_eq!(markdown(editor), "- [ ] one\n    - [ ] two");
    app.tap("Undo");
    app.tap("Undo");
    assert_eq!(markdown(editor), "1. one\n2. two");
    assert!(!is_off(&app, "Redo"));
    app.tap("Redo");
    assert_eq!(markdown(editor), "- [ ] one\n- [ ] two");
}

#[test]
fn a_screen_reader_hears_it_in_the_language_of_the_user() {
    Headless::set_locale("pt-BR");
    let (app, _) = open("");
    let read = app.read();
    for button in ["Negrito", "Lista de tarefas", "Desfazer"] {
        assert!(
            read.iter().any(|read| read == button),
            "{button} in {read:?}"
        );
    }
}
