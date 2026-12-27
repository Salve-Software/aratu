use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let last = signal("Nothing yet");
    let share = icon_button(icons::SHARE, "Share", move || last.set("Shared"));
    let edit = icon_button(icons::EDIT, "Edit", move || last.set("Edited"));
    let add = round_button(icons::ADD, "Add").on_tap(move || last.set("Added"));
    row()
        .center()
        .child(share)
        .child(edit)
        .child(add)
        .child(body(last).flex(1.0))
}
