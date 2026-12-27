use aratu::prelude::*;

const SOME: [Icon; 12] = [
    icons::HOME,
    icons::SEARCH,
    icons::BELL,
    icons::CALENDAR,
    icons::CAMERA,
    icons::CART,
    icons::CHAT,
    icons::DOWNLOAD,
    icons::GLOBE,
    icons::LOCK,
    icons::PIN,
    icons::SUN,
];

pub(crate) fn sample() -> Element {
    let is_liked = signal(false);
    let heart = move || {
        if is_liked.get() {
            icons::HEART.filled()
        } else {
            icons::HEART
        }
    };
    let like = icon_button(heart, "Like", move || is_liked.toggle());
    column()
        .gap(16.0)
        .child(row().wrap().gap(20.0).children(SOME.map(icon)))
        .child(row().center().child(like).child(body("Tap the heart")))
}
