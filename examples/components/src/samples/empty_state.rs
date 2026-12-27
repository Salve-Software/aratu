use aratu::prelude::*;

const NOTE: Icon = Icon::new(include_str!("../../icons/form.svg"));

pub(crate) fn sample() -> Element {
    let state = signal(0);
    let load = move || state.set(2);
    let page = one_of(
        move || state.get(),
        move |state| match state {
            0 => empty_state("No notes yet")
                .icon(NOTE)
                .message("Write down what you see at low tide.")
                .action("New note", || {})
                .into(),
            1 => error_state("Cannot reach the server")
                .message("Check your connection.")
                .action("Try again", load)
                .into(),
            _ => loading_state().message("Loading your notes").into(),
        },
    );
    column()
        .gap(12.0)
        .child(segmented(state, ["Empty", "Failed", "Loading"]))
        .child(page.height(300.0))
}
