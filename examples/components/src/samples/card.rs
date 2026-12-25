use aratu::components::{body, button, card, heading};
use aratu::{Element, Gradient, Rgba, row};

pub(crate) fn sample() -> Element {
    let water = Gradient::new([Rgba::hex(0x0f766e), Rgba::hex(0x35bfad)]).angle(0.6);
    card()
        .child(row().height(96.0).radius(12.0).gradient(water))
        .child(heading("Mangrove at dawn"))
        .child(body("Two hours by boat, with coffee."))
        .child(button("Book").small())
}
