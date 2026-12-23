//! One item: its name, how many, and a way to remove it.

use aratu::components::{ButtonKind, body, button, card, nav_bar, text_field};
use aratu::{Element, Stack, column, effect, row, signal};

use crate::Screen;
use crate::store::{self, Item};

pub(crate) fn title_of(item: &Item) -> String {
    match item.count {
        1 => item.name.clone(),
        count => format!("{count} × {}", item.name),
    }
}

pub(crate) fn screen(screens: Stack<Screen>, id: u64) -> Element {
    let item = store::find(id).unwrap_or_default();
    let (name, count) = (signal(item.name), signal(item.count));
    effect(move || {
        let (name, count) = (name.get(), count.get());
        store::edit(id, |item| (item.name, item.count) = (name, count));
    });
    let remove = move || {
        store::remove(id);
        screens.pop();
    };
    let small = |label: &str| button(label).small().kind(ButtonKind::Secondary);
    let stepper = row()
        .center()
        .gap(14.0)
        .child(body("How many").flex(1.0))
        .child(small("−").on_tap(move || count.update(|count| *count = (*count - 1).max(1))))
        .child(body(move || count.get().to_string()))
        .child(small("+").on_tap(move || count.update(|count| *count += 1)));
    let fields = card()
        .child(text_field(name).label("Name"))
        .child(stepper)
        .child(button("Remove").kind(ButtonKind::Danger).on_tap(remove));
    let bar = nav_bar("Item").on_back(move || {
        screens.pop();
    });
    column()
        .fill()
        .child(bar)
        .child(column().padding(16.0).child(fields))
}
