use aratu::components::checkbox;
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    column()
        .gap(4.0)
        .child(checkbox("Remember this device", signal(true)))
        .child(checkbox("Send me news", signal(false)))
}
