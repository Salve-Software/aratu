use aratu::components::{body, button, heading, sheet};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let content = move || {
        column()
            .gap(14.0)
            .child(heading("Filters"))
            .child(body("Drag it down, tap outside or go back to close it."))
            .child(button("Done").on_tap(move || is_open.set(false)))
    };
    column()
        .child(button("Open").on_tap(move || is_open.set(true)))
        .child(sheet(is_open, content))
}
