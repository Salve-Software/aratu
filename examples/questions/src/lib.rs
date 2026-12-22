//! Questions that expand to show their answers, one at a time.

use std::f32::consts::PI;
use std::time::Duration;

use aratu_ui::{
    Config, Element, Error, Icon, Insets, Rgba, Role, Shadow, Signal, Spring, Transition, Weight,
    column, effect, icon, light_dark, row, safe_area, scroll, show, signal, spring, text,
};
use support::{Arguments, script};

const CHEVRON: Icon = Icon::new(include_str!("../icons/down.svg"));
const SPRING: Spring = Spring::new(2.6, 0.9);
const SCRIPT_INTERVAL: Duration = Duration::from_millis(800);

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

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: questions".into(),
        size: (420.0, 760.0),
        background: Rgba::hex(0xf1f5f9),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    };
    options.run(config, move || {
        let expanded = signal(None);
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |step| {
                let next = step * 3 % QUESTIONS.len();
                expanded.set((step % 4 != 3).then_some(next));
            });
        }
        screen(expanded)
    })
}

fn title_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xf1f5f9))
}

fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x475569), Rgba::hex(0x94a3b8))
}

fn header(
    question: &str,
    is_expanded: impl Fn() -> bool + Copy + 'static,
    on_tap: impl Fn() + 'static,
) -> Element {
    let rotation = signal(0.0);
    effect(move || {
        let target = if is_expanded() { PI } else { 0.0 };
        spring(rotation, target, SPRING);
    });
    let label = text(question)
        .font_size(17.0)
        .weight(Weight::SEMIBOLD)
        .color(title_color())
        .grow(1.0)
        .shrink(1.0);
    let chevron = icon(CHEVRON)
        .font_size(18.0)
        .color(muted_color())
        .rotation(move || rotation.get());
    row()
        .center()
        .gap(12.0)
        .padding(16.0)
        .on_tap(on_tap)
        .accessibility_role(Role::Button)
        .accessibility_value(move || {
            let state = if is_expanded() { "open" } else { "closed" };
            state.to_owned()
        })
        .child(label)
        .child(chevron)
}

fn answer(answer: &'static str) -> Element {
    let label = text(answer)
        .font_size(15.0)
        .line_height(22.0)
        .color(muted_color());
    column()
        .padding_edges(Insets::horizontal(16.0) + Insets::bottom(16.0))
        .transition(Transition::fade().spring(SPRING))
        .child(label)
}

fn card(index: usize, expanded: Signal<Option<usize>>) -> Element {
    let (question, answer_text) = QUESTIONS[index];
    let is_expanded = move || expanded.get() == Some(index);
    let toggle = move || {
        let is_open = expanded.get_untracked() == Some(index);
        expanded.set((!is_open).then_some(index));
    };
    column()
        .shrink(0.0)
        .radius(14.0)
        .background(light_dark(Rgba::WHITE, Rgba::hex(0x1e293b)))
        .shadow(Shadow {
            color: Rgba::new(15, 23, 42, 28),
            blur: 10.0,
            offset: [0.0, 2.0],
            spread: 0.0,
        })
        .animate_layout(SPRING)
        .child(header(question, is_expanded, toggle))
        .child(show(is_expanded, move || answer(answer_text)))
}

fn screen(expanded: Signal<Option<usize>>) -> Element {
    let title = text("Questions")
        .font_size(30.0)
        .bold()
        .color(title_color())
        .accessibility_role(Role::Header);
    scroll()
        .fill()
        .gap(12.0)
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .child(title)
        .children((0..QUESTIONS.len()).map(|index| card(index, expanded)))
}

aratu_ui::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    fn visible_answers(app: &Headless) -> usize {
        let labels = app.read();
        let answers = QUESTIONS.iter().map(|(_, answer)| *answer);
        answers
            .filter(|answer| labels.iter().any(|label| label == answer))
            .count()
    }

    #[test]
    fn only_one_question_is_expanded_at_a_time() {
        let expanded = signal(None);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || screen(expanded));
        assert_eq!(visible_answers(&app), 0);
        for (index, (question, _)) in QUESTIONS.iter().enumerate().take(3) {
            app.tap(question);
            app.advance(5.0);
            assert_eq!((expanded.get(), visible_answers(&app)), (Some(index), 1));
        }
        app.tap(QUESTIONS[2].0);
        app.advance(5.0);
        assert_eq!((expanded.get(), visible_answers(&app)), (None, 0));
    }
}
