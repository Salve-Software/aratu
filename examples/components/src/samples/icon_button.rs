use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let last = signal("Nothing yet");
    let share = icon_button(icons::SHARE, "Share", move || last.set("Shared"));
    let edit = icon_button(icons::EDIT, "Edit", move || last.set("Edited"));
    row()
        .center()
        .child(share)
        .child(edit)
        .child(body(last).flex(1.0))
}
