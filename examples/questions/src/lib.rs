//! Questions that open to their answers, one at a time, while the others make room.

use std::f32::consts::PI;
use std::time::Duration;

use aratu_ui::{
    Appearance, Config, Element, Icon, Insets, Rgba, Role, Shadow, Signal, Spring, Transition,
    Weight, after, appearance, column, effect, icon, row, safe_area, scroll, show, signal, spring,
    text,
};

const DOWN: Icon = Icon::new(include_str!("../icons/down.svg"));
/// How long a question stays open when the app opens them by itself.
const PACE: Duration = Duration::from_millis(800);

const QUESTIONS: [(&str, &str); 7] = [
    (
        "What is an aratu?",
        "A small crab of the mangroves on the Atlantic coast of the Americas. One kind, Aratus \
         pisonii, spends most of its life up in the trees.",
    ),
    (
        "What does it eat?",
        "Mostly the leaves of the mangrove it lives in, which it scrapes with its claws, and an \
         insect now and then.",
    ),
    (
        "Why does it climb?",
        "The tide comes in, and fish come with it. Up on a trunk it is out of the way of both. \
         When it is chased there it runs around to the other side, and when that is not enough it \
         lets go and drops into the water.",
    ),
    ("Does it pinch?", "It would rather run."),
    (
        "How does it breathe in a tree?",
        "Through gills, as other crabs do. It takes water along to keep them wet.",
    ),
    (
        "When is it easiest to see?",
        "At low tide, with no wind, and from far away. It sees you first.",
    ),
    (
        "Is it named after this?",
        "The other way around. What was wanted was something small and quick that is at home where \
         others only visit.",
    ),
];

/// The spring that everything on the screen moves by, for all of it to keep together.
fn model() -> Spring {
    Spring::new(2.6, 0.9)
}

fn shade(light: u32, dark: u32) -> impl Fn() -> Rgba + Copy {
    move || {
        Rgba::hex(match appearance() {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }
}

fn question(
    at: usize,
    asked: &str,
    answer: &'static str,
    opened: Signal<Option<usize>>,
) -> Element {
    let is_open = move || opened.get() == Some(at);
    let turned = signal(0.0_f32);
    effect(move || spring(turned, f32::from(u8::from(is_open())), model()));
    let ink = shade(0x0f172a, 0xf1f5f9);
    let muted = shade(0x475569, 0x94a3b8);
    let head = row()
        .center()
        .gap(12.0)
        .padding(16.0)
        .on_tap(move || opened.update(|open| *open = (*open != Some(at)).then_some(at)))
        .accessibility_role(Role::Button)
        .accessibility_value(move || (if is_open() { "open" } else { "closed" }).into())
        .child(
            text(asked)
                .font_size(17.0)
                .weight(Weight::SEMIBOLD)
                .color(ink)
                .grow(1.0)
                .shrink(1.0),
        )
        .child(
            icon(DOWN)
                .font_size(18.0)
                .color(muted)
                .rotation(move || turned.get() * PI),
        );
    let answer = move || {
        let answer = text(answer).font_size(15.0).line_height(22.0).color(muted);
        let padding = Insets {
            right: 16.0,
            bottom: 16.0,
            left: 16.0,
            ..Insets::default()
        };
        let answer = column().padding_edges(padding).child(answer);
        answer.transition(Transition::fade().spring(model()))
    };
    column()
        .shrink(0.0)
        .radius(14.0)
        .background(shade(0xffffff, 0x1e293b))
        .shadow(Shadow {
            color: Rgba::new(15, 23, 42, 28),
            blur: 10.0,
            offset: [0.0, 2.0],
            spread: 0.0,
        })
        .animate_layout(model())
        .child(head)
        .child(show(is_open, answer))
}

/// Opens one question after another, over and over.
pub fn go_through(opened: Signal<Option<usize>>, turn: usize) {
    after(PACE, move || {
        opened.set((!turn.is_multiple_of(4)).then_some(turn * 3 % QUESTIONS.len()));
        go_through(opened, turn + 1);
    });
}

pub fn screen(opened: Signal<Option<usize>>) -> Element {
    let title = text("Questions")
        .font_size(30.0)
        .bold()
        .color(shade(0x0f172a, 0xf1f5f9))
        .accessibility_role(Role::Header);
    let questions = QUESTIONS.into_iter().enumerate();
    let questions = questions.map(|(at, (asked, answer))| question(at, asked, answer, opened));
    scroll()
        .fill()
        .gap(12.0)
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .child(title)
        .children(questions)
}

pub fn config() -> Config {
    Config {
        title: "Aratu: questions".into(),
        size: (420.0, 760.0),
        background: Rgba::hex(0xf1f5f9),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    }
}

aratu_ui::android_main!(|| aratu_ui::run(config(), || {
    let opened = signal(None);
    if option_env!("ARATU_SCRIPT") == Some("--auto") {
        go_through(opened, 1);
    }
    screen(opened)
}));

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn a_question_opens_to_its_answer_and_closes_the_one_before() {
        let opened = signal(None);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || screen(opened));
        let answers = |app: &Headless| {
            let read = app.read();
            let is_answer = |read: &&String| QUESTIONS.iter().any(|(_, answer)| answer == *read);
            read.iter().filter(is_answer).count()
        };
        assert_eq!(answers(&app), 0);
        for (at, (asked, _)) in QUESTIONS.iter().enumerate().take(3) {
            app.tap(asked);
            app.advance(5.0);
            assert_eq!((opened.get(), answers(&app)), (Some(at), 1));
        }
        app.tap(QUESTIONS[2].0);
        app.advance(5.0);
        assert_eq!((opened.get(), answers(&app)), (None, 0));
    }
}
