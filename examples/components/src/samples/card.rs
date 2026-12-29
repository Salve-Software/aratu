use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let water = Gradient::new([Rgba::hex(0x0f766e), Rgba::hex(0x35bfad)]).angle(0.6);
    let is_booked = signal(false);
    let book = button("Book").small().disabled(is_booked);
    card()
        .clip()
        .child(row().height(96.0).gradient(water).edge_to_edge())
        .child(heading("Mangrove at dawn"))
        .child(body("Two hours by boat, with coffee."))
        .child(book.on_tap(move || is_booked.set(true)))
}
