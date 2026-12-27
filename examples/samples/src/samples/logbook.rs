//! Rows in a database: what is written or deleted there changes the list, and their sum, by itself.

use aratu::database::Database;
use aratu::prelude::*;
use serde::Deserialize;

const TABLES: &[&str] = &["CREATE TABLE catches (
    id INTEGER PRIMARY KEY,
    fish TEXT NOT NULL,
    kilos REAL NOT NULL
)"];

#[derive(Clone, PartialEq, Deserialize)]
struct Catch {
    id: i64,
    fish: String,
    kilos: f64,
}

pub(crate) fn sample() -> Element {
    let book = Database::open("logbook.db", TABLES);
    let catches = book.live::<Catch, _>("SELECT * FROM catches ORDER BY id DESC", ());
    let is_adding = signal(false);
    let deleting = book.clone();
    let rows = list_of(
        catches,
        |catch| catch.id,
        move |catch| catch_row(&deleting, catch),
    );
    let content = column()
        .child(show(move || catches.is_empty(), no_catch))
        .child(rows.flex(1.0))
        .child(sheet(is_adding, move || form_of(&book, is_adding)));
    let has_some = move || catches.with(|catches| !catches.is_empty());
    let total = move || {
        let kilos = |catches: &Vec<Catch>| catches.iter().map(|catch| catch.kilos).sum::<f64>();
        caption(move || format!("{:.1} kg in all", catches.with(kilos)))
    };
    page("Logbook")
        .action(icons::ADD, "Add a catch", move || is_adding.set(true))
        .filled_by(content)
        .footer(show(has_some, total))
        .into()
}

fn no_catch() -> Element {
    let page = empty_state("No catch yet");
    page.message("What you add is here tomorrow too.").into()
}

fn catch_row(book: &Database, catch: Signal<Catch>) -> Element {
    let (book, id) = (book.clone(), catch.get_untracked().id);
    let delete = move || book.execute("DELETE FROM catches WHERE id = ?1", (id,));
    let weight = move || format!("{:.1} kg", catch.get().kilos);
    let row = list_row(move || catch.get().fish).value(weight);
    swipeable(row)
        .trailing(swipe_action("Delete", delete).destructive())
        .into()
}

fn form_of(book: &Database, is_adding: Signal<bool>) -> Element {
    let (book, form) = (book.clone(), form());
    let (fish, kilos) = (signal(String::new()), signal(1.0));
    let add = move || {
        if form.check() {
            let insert = "INSERT INTO catches (fish, kilos) VALUES (?1, ?2)";
            book.execute(insert, (fish.get().trim(), kilos.get()));
            is_adding.set(false);
        }
    };
    let weight = stepper(kilos).step(0.5).range(0.5..=90.0).label("Weight");
    let weight = weight.text(|kilos| format!("{kilos:.1} kg"));
    column()
        .gap(16.0)
        .child(text_field(fish).label("Fish").check(form, |fish| {
            fish.trim().is_empty().then_some("Which fish was it?")
        }))
        .child(list_row("Weight").stepper(weight))
        .child(button("Add").on_tap(add))
}
