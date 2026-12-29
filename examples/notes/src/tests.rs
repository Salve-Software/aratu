use aratu::database::delay_first_rows;
use aratu::{Error, Headless};
use serde_json::json;
use support::Arguments;

use super::{app, run};

fn start() -> Result<(), Error> {
    run(Arguments::from_script(None))
}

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
fn another_app_gets_the_note_that_it_asks_for() {
    let mut app = open();
    write_note(&mut app, "Groceries", "Mangoes");
    write_note(&mut app, "Beach", "Sunscreen");
    app.relaunch(|| {
        Headless::give(json!({ "search": "bea", "picks": true }));
        start()
    });
    app.settle();
    assert!(app.find("Groceries").is_none());
    app.tap("Beach");
    assert_eq!(Headless::answers::<String>(), ["Beach"]);
    assert!(
        app.find("New note").is_some(),
        "it stays until the other app closes it"
    );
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

#[test]
fn a_swipe_deletes_a_note() {
    let mut app = open();
    write_note(&mut app, "Groceries", "Mangoes");
    write_note(&mut app, "Beach", "Sunscreen");
    let [x, y, width, height] = app.find("Beach").expect("the row").frame;
    let [right, middle] = [x + width - 10.0, y + height / 2.0];
    app.drag([right, middle], [right - 320.0, middle], 0.3);
    app.settle();
    assert!(app.find("Beach").is_none());

    app.act("Groceries", "Delete");
    app.settle();
    assert!(app.find("No notes yet").is_some());
}

#[test]
fn an_empty_note_is_not_kept_by_an_app_that_is_closed() {
    let mut app = Headless::launch(start);
    app.tap("New note");
    app.settle();
    app.relaunch(start);
    app.settle();
    assert!(app.find("No notes yet").is_some(), "{:?}", app.read());
}

fn title_in_editor(app: &Headless) -> Option<String> {
    app.find("Title").map(|field| field.value)
}

#[test]
fn a_note_is_whole_in_its_editor_also_when_the_disk_is_slow() {
    delay_first_rows();
    let mut app = Headless::launch(start);
    write_note(&mut app, "Groceries", "Mangoes");
    app.tap("Groceries");
    app.settle();
    assert_eq!(title_in_editor(&app).as_deref(), Some("Groceries"));
    app.tap("Title");
    app.type_text(" today");
    app.go_back();
    app.settle();
    assert!(
        app.find("Groceries today, Mangoes").is_some(),
        "{:?}",
        app.read()
    );
}

#[test]
fn nobody_is_told_that_there_are_no_notes_while_they_are_read() {
    let mut app = Headless::launch(start);
    write_note(&mut app, "Groceries", "Mangoes");
    delay_first_rows();
    app.relaunch(start);
    assert_eq!(app.find("No notes yet"), None);
    assert_eq!(app.find("Groceries"), None, "the disk is slow");
    app.settle();
    assert!(app.find("Groceries").is_some());
}

#[test]
fn a_note_is_still_open_once_the_system_ended_the_app() {
    let mut app = Headless::launch(start);
    write_note(&mut app, "Groceries", "Mangoes");
    app.tap("Groceries");
    app.settle();
    app.restart(start);
    app.settle();
    assert_eq!(title_in_editor(&app).as_deref(), Some("Groceries"));
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(start);
}
