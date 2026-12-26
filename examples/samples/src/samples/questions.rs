//! Cards that open and close. The others make room, and an arrow turns with its card.

use std::f32::consts::PI;

use aratu::components::{body, card, heading, page, theme};
use aratu::{Element, Icon, Signal, Spring, Transition, icon, row, show, signal, sprung};

const DOWN: Icon = Icon::new(
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2"><path d="m6 9 6 6 6-6"/></svg>"#,
);
const MOTION: Spring = Spring::new(2.6, 0.9);

const QUESTIONS: [[&str; 2]; 3] = [
    [
        "What does it eat?",
        "The leaves of the mangrove that it lives in, and an insect now and then.",
    ],
    [
        "Why does it climb?",
        "The tide comes in, and fish come with it. Up on a trunk it is out of the way of both.",
    ],
    ["Does it pinch?", "It would rather run."],
];

pub(crate) fn sample() -> Element {
    let open = signal(None);
    let questions = QUESTIONS.into_iter().enumerate();
    let questions = questions.map(|(at, texts)| question(open, at, texts));
    page("The crab").children(questions).into()
}

fn question(open: Signal<Option<usize>>, at: usize, [asked, answer]: [&'static str; 2]) -> Element {
    let is_open = move || open.get() == Some(at);
    let turn = sprung(move || if is_open() { PI } else { 0.0 }, MOTION);
    let arrow = icon(DOWN).color(theme::muted_text).rotation(turn);
    let answer = move || body(answer).transition(Transition::fade().spring(MOTION));
    card()
        .animate_layout(MOTION)
        .on_tap(move || open.set((!is_open()).then_some(at)))
        .child(row().center().child(heading(asked).flex(1.0)).child(arrow))
        .child(show(is_open, answer))
}
