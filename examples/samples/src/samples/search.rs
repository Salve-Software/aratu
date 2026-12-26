//! A search on another thread, after a pause in the typing. Each letter ends the search before, and
//! each row reads what is at its place: `list_of` would copy all twenty thousand.

use std::time::Duration;

use aratu::components::{caption, list_row, page, text_field};
use aratu::{Element, Signal, background, column, effect, measured_list, signal, sleep, spawn};

const NAMES: [&str; 8] = [
    "Albatross",
    "Barnacle",
    "Curlew",
    "Dipper",
    "Egret",
    "Fulmar",
    "Gannet",
    "Heron",
];

fn search(words: &str) -> Vec<String> {
    let names = (0..20_000).map(|at| format!("{} {at}", NAMES[at % NAMES.len()]));
    let has_words = |name: &String| name.to_lowercase().contains(words);
    names.filter(has_words).collect()
}

pub(crate) fn sample() -> Element {
    let (words, found) = (signal(String::new()), signal(Vec::new()));
    effect(move || {
        let words = words.get().to_lowercase();
        spawn(async move {
            sleep(Duration::from_millis(150)).await;
            found.set(background(move || search(&words)).await);
        });
    });
    let row = move |index: Signal<usize>| {
        list_row(move || found.with(|found| found[index.get()].clone())).into()
    };
    let rows = measured_list(move || found.with(Vec::len), 52.0, row)
        .keys(move |index| found.with(|found| found[index].clone()));
    let field = text_field(words).placeholder("Find a boat");
    let count = caption(move || format!("{} boats", found.with(Vec::len)));
    let above = column().padding(16.0).gap(8.0).child(field).child(count);
    let content = column().child(above).child(rows.flex(1.0));
    page("Find").filled_by(content).into()
}
