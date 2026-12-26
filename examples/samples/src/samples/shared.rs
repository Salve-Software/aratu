//! A grid of pictures. One that is tapped grows into a screen of its own, and goes back with it.

use aratu::components::{body, page, title};
use aratu::{Element, Gradient, Rgba, Spring, Stack, column, row, stack};

const GROW: Spring = Spring::new(2.6, 1.0);
const SKIES: [(&str, u32, u32); 6] = [
    ("Dawn", 0x1e3a5f, 0xf2a65a),
    ("Morning", 0x7ec8e3, 0xeaf6f6),
    ("Noon", 0x2f80ed, 0x9ad1ff),
    ("Storm", 0x2b2d42, 0x8d99ae),
    ("Dusk", 0x5b2a86, 0xf7b2bd),
    ("Night", 0x0b1026, 0x3a4a7a),
];

#[derive(Clone, Copy)]
enum Screen {
    Grid,
    Sky(usize),
}

pub(crate) fn sample() -> Element {
    let screens = Stack::new(Screen::Grid);
    stack(screens, move |screen| match screen {
        Screen::Grid => grid(screens),
        Screen::Sky(number) => sky(number),
    })
}

fn picture(number: usize) -> Element {
    let (_, top, bottom) = SKIES[number];
    row()
        .radius(16.0)
        .gradient(Gradient::new([top, bottom].map(Rgba::hex)))
        .shared_element(move || number, GROW)
}

fn grid(screens: Stack<Screen>) -> Element {
    let cell = |number: usize| {
        let picture = picture(number)
            .flex(1.0)
            .on_tap(move || screens.push(Screen::Sky(number)))
            .accessibility_label(SKIES[number].0);
        let half = column().width_fraction(0.5).height(140.0);
        half.padding(6.0).child(picture)
    };
    let cells = row().wrap().children((0..SKIES.len()).map(cell));
    page("Skies").child(cells).into()
}

fn sky(number: usize) -> Element {
    let name = SKIES[number].0;
    page(name)
        .child(picture(number).height(320.0))
        .child(title(name))
        .child(body("Seen from the pier."))
        .into()
}
