//! A list that is kept on the disk: what is added or deleted changes it, and its sum, by itself.

use aratu::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Catch {
    id: u64,
    fish: String,
    kilos: f64,
}

pub(crate) fn sample() -> Element {
    let catches = persisted("catches", Vec::<Catch>::new());
    let is_adding = signal(false);
    let rows = list_of(
        catches,
        |catch| catch.id,
        move |catch| catch_row(catches, catch),
    );
    let is_empty = move || catches.with(Vec::is_empty);
    let content = column()
        .child(show(is_empty, no_catch))
        .child(rows.flex(1.0))
        .child(sheet(is_adding, move || form_of(catches, is_adding)));
    let total = move || {
        let kilos = |catches: &Vec<Catch>| catches.iter().map(|catch| catch.kilos).sum::<f64>();
        caption(move || format!("{:.1} kg in all", catches.with(kilos)))
    };
    page("Logbook")
        .action(icons::ADD, "Add a catch", move || is_adding.set(true))
        .filled_by(content)
        .footer(show(move || !is_empty(), total))
        .into()
}

fn no_catch() -> Element {
    let page = empty_state("No catch yet");
    page.message("What you add is here tomorrow too.").into()
}

fn catch_row(catches: Signal<Vec<Catch>>, catch: Signal<Catch>) -> Element {
    let delete = move || catches.retain(|other| other.id != catch.get().id);
    let weight = move || format!("{:.1} kg", catch.get().kilos);
    let row = list_row(move || catch.get().fish).value(weight);
    swipeable(row)
        .trailing(swipe_action("Delete", delete).destructive())
        .into()
}

fn form_of(catches: Signal<Vec<Catch>>, is_adding: Signal<bool>) -> Element {
    let form = form();
    let (fish, kilos) = (signal(String::new()), signal(1.0));
    let add = move || {
        if form.check() {
            let (fish, kilos) = (fish.get().trim().to_owned(), kilos.get());
            catches.update(|catches| {
                let id = catches.first().map_or(1, |last| last.id + 1);
                catches.insert(0, Catch { id, fish, kilos });
            });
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
