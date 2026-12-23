use aratu::components::radio_group;
use aratu::{Element, signal};

pub(crate) fn sample() -> Element {
    let size = signal(1);
    radio_group(size, ["Small", "Medium", "Large"])
}
