use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let taps = signal(0);
    let count = move || taps.update(|taps| *taps += 1);
    let bar = nav_bar("Tide table")
        .on_back(count)
        .action(icons::SHARE, "Share", count);
    column()
        .child(bar)
        .child(caption(move || format!("Tapped {} times", taps.get())))
}
