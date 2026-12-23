use aratu::components::{caption, spinner};
use aratu::{Align, Element, row};

pub(crate) fn sample() -> Element {
    row()
        .gap(12.0)
        .align(Align::Center)
        .child(spinner())
        .child(caption("Loading"))
}
