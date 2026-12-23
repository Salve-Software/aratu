use aratu::components::{body, button, card, heading};
use aratu::{Element, Gradient, Rgba, row};

pub(crate) fn sample() -> Element {
    let water = Gradient {
        from: Rgba::hex(0x0f766e),
        to: Rgba::hex(0x35bfad),
        radians: 0.6,
    };
    card()
        .child(row().height(96.0).radius(12.0).gradient(water))
        .child(heading("Mangrove at dawn"))
        .child(body("Two hours by boat, with coffee."))
        .child(button("Book").small())
}
