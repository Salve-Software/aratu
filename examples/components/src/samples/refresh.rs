use std::time::Duration;

use aratu::components::{list_row, refreshable};
use aratu::{Element, Signal, column, list, signal, sleep, spawn};

pub(crate) fn sample() -> Element {
    let (count, is_loading) = (signal(12_usize), signal(false));
    let load = move || {
        spawn(async move {
            sleep(Duration::from_millis(1_500)).await;
            count.update(|count| *count += 1);
            is_loading.set(false);
        });
    };
    let boat = move |index: Signal<usize>| {
        let title = list_row(move || format!("Boat {}", count.get() - index.get()));
        title.subtitle("Back with the tide").into()
    };
    let boats = list(count, 72.0, boat);
    column()
        .height(320.0)
        .child(refreshable(boats, is_loading, load))
}
