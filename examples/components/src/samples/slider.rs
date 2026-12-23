use aratu::components::{caption, slider};
use aratu::{Element, column, signal};

pub(crate) fn sample() -> Element {
    let volume = signal(0.4);
    let guests = signal(4.0);
    column()
        .gap(12.0)
        .child(slider(volume).label("Volume"))
        .child(slider(guests).range(1.0..=8.0).step(1.0).label("Guests"))
        .child(caption(move || format!("A table for {}", guests.get())))
}
