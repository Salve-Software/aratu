use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    row()
        .gap(12.0)
        .align(Align::Center)
        .child(spinner())
        .child(caption("Loading"))
}
