//! A diary that only the owner of the phone opens: it asks as the app opens or comes back, closes when
//! the app is left, and is covered while something is in front of it.

use aratu::biometrics::{Error, authenticate};
use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let problem = signal(None);
    let open = move || {
        spawn(async move {
            let answer = authenticate("Open your diary").await;
            problem.set(answer.err());
            is_open.set(answer.is_ok());
        });
    };
    effect(move || {
        if app_state() == AppState::Hidden {
            is_open.set(false);
        }
    });
    open();
    on_resume(open);
    let is_covered = move || is_open.get() && app_state() != AppState::Active;
    let content = one_of(is_open, move |is_open| {
        if is_open {
            diary()
        } else {
            closed(problem, open)
        }
    });
    let content = column()
        .child(content.flex(1.0))
        .child(show(is_covered, cover));
    page("Diary").filled_by(content).into()
}

fn diary() -> Element {
    let words = persisted("diary", String::new());
    let field = multiline_text_field(words).label("Today");
    scroll().padding(16.0).child(field)
}

fn closed(problem: Signal<Option<Error>>, open: impl Fn() + 'static) -> Element {
    let why = move || match problem.get() {
        Some(Error::NotSetUp) => {
            "This phone has no code. Set one in its settings, and then come back."
        }
        Some(Error::Failed) => "The phone did not know you.",
        Some(Error::Canceled) | None => "Only you can read it.",
    };
    let page = empty_state("Your diary is closed").icon(icons::LOCK);
    page.message(why).action("Open", open).into()
}

fn cover() -> Element {
    column().absolute().inset(0.0).background(theme::background)
}
