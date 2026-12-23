use aratu::components::wheel;
use aratu::{Element, signal};

const SIZES: [&str; 6] = ["XS", "S", "M", "L", "XL", "XXL"];

pub(crate) fn sample() -> Element {
    let size = signal(2);
    wheel(size, SIZES.len(), |index| SIZES[index].to_owned())
        .label("Size")
        .into()
}
