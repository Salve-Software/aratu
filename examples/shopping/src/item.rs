//! One item: its name, how many, and a way to remove it.

use aratu::prelude::*;

use crate::store::{self, Item};
use crate::words;

pub(crate) fn title_of(item: &Item) -> String {
    match item.count {
        1 => item.name.clone(),
        count => words::several(count, &item.name),
    }
}

pub(crate) fn screen(id: u64) -> Element {
    let item = store::find(id).unwrap_or_default();
    let (name, count) = (signal(item.name), signal(item.count));
    effect(move || {
        let (name, count) = (name.get(), count.get());
        store::edit(id, |item| (item.name, item.count) = (name, count));
    });
    let take_away = move || {
        store::remove(id);
        go_back();
    };
    let step = |sign: &str| button(sign).kind(ButtonKind::Secondary);
    let stepper = row()
        .center()
        .gap(14.0)
        .child(body(words::how_many()).flex(1.0))
        .child(step("−").on_tap(move || count.update(|count| *count = (*count - 1).max(1))))
        .child(body(count))
        .child(step("+").on_tap(move || count.update(|count| *count += 1)));
    let remove = button(words::remove())
        .kind(ButtonKind::Danger)
        .on_tap(take_away);
    let fields = card()
        .child(text_field(name).label(words::name()))
        .child(stepper)
        .child(remove);
    page(words::item()).child(fields).into()
}
