use std::time::Duration;

use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let is_saving = signal(false);
    let save = move || {
        is_saving.set(true);
        spawn(async move {
            sleep(Duration::from_millis(1_200)).await;
            is_saving.set(false);
        });
    };
    let others = [
        ("Cancel", ButtonKind::Secondary),
        ("Learn more", ButtonKind::Plain),
        ("Delete", ButtonKind::Danger),
        ("Delete account", ButtonKind::PlainDanger),
    ];
    column()
        .gap(12.0)
        .child(button("Save").on_tap(save).busy(is_saving))
        .children(others.map(|(label, kind)| button(label).kind(kind).on_tap(|| {})))
        .child(button("Not now").small().disabled(true))
}
