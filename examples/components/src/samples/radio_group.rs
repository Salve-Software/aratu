use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let size = signal(1);
    radio_group(size, ["Small", "Medium", "Large"]).into()
}
