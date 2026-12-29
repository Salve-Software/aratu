//! Words over a picture that fills its card, and a button that stays at the bottom of the screen.

use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let price = column()
        .flex(1.0)
        .child(caption("From"))
        .child(body("R$ 80").bold());
    let below = row().align(Align::Center).child(price);
    let has_asked = signal(false);
    let book = button("Book").on_tap(move || has_asked.set(true));
    let question = dialog(has_asked, "Book for Saturday?")
        .action("Not yet", ButtonKind::Secondary, || {})
        .action("Book", ButtonKind::Primary, || {});
    page("A trip by boat")
        .child(poster())
        .child(facts())
        .child(body("Two hours through the mangrove, with coffee."))
        .child(question)
        .footer(below.child(book))
        .into()
}

fn poster() -> Element {
    let dawn = Gradient::new([Rgba::hex(0x1e3a5f), Rgba::hex(0xf2a65a)]);
    let picture = row().absolute().inset(0.0).gradient(dawn);
    let shade = Gradient::new([Rgba::TRANSPARENT, Rgba::BLACK.with_opacity(0.6)]);
    let words = column()
        .relative()
        .flex(1.0)
        .justify(Justify::End)
        .padding(16.0)
        .gradient(shade)
        .child(title("Mangrove at dawn").color(Rgba::WHITE))
        .child(caption("Every Saturday").color(Rgba::WHITE));
    column()
        .aspect_ratio(1.4)
        .radius(20.0)
        .clip()
        .child(picture)
        .child(words)
}

fn facts() -> Element {
    let fact = |words| {
        text(words)
            .font_size(14.0)
            .color(theme::text)
            .padding_edges(Insets::horizontal(12.0) + Insets::vertical(6.0))
            .radius(16.0)
            .background(theme::field)
    };
    let facts = [
        "2 hours",
        "Up to 8 people",
        "Coffee",
        "Children from 6",
        "By boat",
    ];
    row().wrap().gap(8.0).children(facts.map(fact))
}
