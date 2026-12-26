use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let message = signal(None);
    column()
        .child(button("Archive").on_tap(move || message.set(Some("Archived".to_owned()))))
        .child(toast(message))
}
