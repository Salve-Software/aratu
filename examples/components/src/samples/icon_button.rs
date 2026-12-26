use aratu::prelude::*;

const SHARE: Icon = Icon::new(include_str!("../../icons/share.svg"));
const EDIT: Icon = Icon::new(include_str!("../../icons/edit.svg"));

pub(crate) fn sample() -> Element {
    let last = signal("Nothing yet");
    row()
        .child(icon_button(SHARE, "Share", move || last.set("Shared")))
        .child(icon_button(EDIT, "Edit", move || last.set("Edited")))
        .center()
        .child(body(last).flex(1.0))
}
