use aratu::Headless;

use super::app;

fn open() -> Headless {
    Headless::new(390.0, 844.0, 2.0, app)
}

fn write_note(app: &mut Headless, title: &str, body: &str) {
    app.tap("New note");
    app.settle();
    app.tap("Title");
    app.type_text(title);
    app.tap("Write something");
    app.type_text(body);
    app.go_back();
    app.settle();
}

#[test]
fn a_note_is_in_the_list_with_its_first_line() {
    let mut app = open();
    assert!(app.find("No notes yet").is_some());
    write_note(&mut app, "Groceries", "Mangoes\nCoffee");
    assert!(app.find("No notes yet").is_none());
    assert!(app.find("Groceries").is_some());
    assert!(app.find("Mangoes").is_some());
}

#[test]
fn a_search_shows_the_notes_with_the_text() {
    let mut app = open();
    write_note(&mut app, "Groceries", "Mangoes");
    write_note(&mut app, "Beach", "Sunscreen and a book");
    app.tap("Search");
    app.type_text("book");
    app.settle();
    assert!(app.find("Beach").is_some());
    assert!(app.find("Groceries").is_none());
    app.type_text("s");
    app.settle();
    assert!(app.find("No note has this text").is_some());
}

#[test]
fn an_empty_note_is_not_kept() {
    let mut app = open();
    app.tap("New note");
    app.settle();
    app.go_back();
    app.settle();
    assert!(app.find("No notes yet").is_some());
}

#[test]
fn a_deleted_note_leaves_the_list() {
    let mut app = open();
    write_note(&mut app, "Groceries", "Mangoes");
    app.tap("Groceries");
    app.settle();
    app.tap("Delete note");
    app.settle();
    assert!(app.find("No notes yet").is_some());
}
