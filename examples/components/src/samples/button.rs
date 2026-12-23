use std::time::Duration;

use aratu::components::{ButtonKind, button};
use aratu::{Element, column, signal, sleep, spawn};

pub(crate) fn sample() -> Element {
    let is_saving = signal(false);
    let save = move || {
        is_saving.set(true);
        spawn(async move {
            sleep(Duration::from_millis(1_200)).await;
            is_saving.set(false);
        });
    };
    column()
        .gap(12.0)
        .child(button("Save").on_tap(save).busy(move || is_saving.get()))
        .child(button("Cancel").kind(ButtonKind::Secondary))
        .child(button("Learn more").kind(ButtonKind::Plain))
        .child(button("Delete").kind(ButtonKind::Danger))
        .child(button("Not now").small().disabled(|| true))
}
