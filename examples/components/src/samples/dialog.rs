use aratu::components::{ButtonKind, button, dialog};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let question = dialog(is_open, "Delete the note?")
        .message("It cannot be undone.")
        .action("Keep", ButtonKind::Secondary, || {})
        .action("Delete", ButtonKind::Danger, || {});
    column()
        .child(
            button("Delete")
                .kind(ButtonKind::Danger)
                .on_tap(move || is_open.set(true)),
        )
        .child(question)
}
