use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let (notes, message) = (signal(3), signal(None));
    let archive = move || {
        notes.update(|notes| *notes -= 1);
        let undo = move || notes.update(|notes| *notes += 1);
        message.set(Some(Toast::new("Note archived").action("Undo", undo)));
    };
    column()
        .gap(12.0)
        .child(body(move || format!("{} notes", notes.get())))
        .child(
            button("Archive one")
                .on_tap(archive)
                .disabled(move || notes.get() == 0),
        )
        .child(toast(message))
}
