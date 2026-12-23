use aratu::components::{caption, nav_bar};
use aratu::{Element, Icon, column, signal};

const SHARE: Icon = Icon::new(include_str!("../../icons/share.svg"));

pub(crate) fn sample() -> Element {
    let taps = signal(0);
    let bar = nav_bar("Tide table")
        .on_back(move || taps.update(|taps| *taps += 1))
        .action(SHARE, "Share", move || taps.update(|taps| *taps += 1));
    column()
        .child(bar)
        .child(caption(move || format!("Tapped {} times", taps.get())))
}
