//! A screen that asks another one for something: the harbors that a trip goes from and to.

use aratu::components::{list_row, page, separator, theme};
use aratu::{Element, Icon, Signal, Stack, column, go_back, icon, saved, scroll, stack};
use serde::{Deserialize, Serialize};

const CHECK: Icon = Icon::new(
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.5"><path d="m5 13 4 4L19 7"/></svg>"#,
);
const HARBORS: [&str; 4] = ["Ilhabela", "Paraty", "Santos", "Ubatuba"];

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Screen {
    Trip,
    Choose(End),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum End {
    From,
    To,
}

pub(crate) fn sample() -> Element {
    let screens = Stack::saved("screens", Screen::Trip);
    let (from, to) = (saved("from", None), saved("to", None));
    stack(screens, move |screen| match screen {
        Screen::Trip => trip(screens, from, to),
        Screen::Choose(End::From) => choose("From", from),
        Screen::Choose(End::To) => choose("To", to),
    })
}

fn trip(
    screens: Stack<Screen>,
    from: Signal<Option<String>>,
    to: Signal<Option<String>>,
) -> Element {
    let field = move |name: &str, harbor: Signal<Option<String>>, end| {
        list_row(name)
            .subtitle(move || harbor.get().unwrap_or("Choose a harbor".into()))
            .chevron()
            .on_tap(move || screens.push(Screen::Choose(end)))
    };
    let fields = column()
        .child(field("From", from, End::From))
        .child(separator())
        .child(field("To", to, End::To));
    page("A trip").filled_by(fields).into()
}

fn choose(name: &str, chosen: Signal<Option<String>>) -> Element {
    let row = move |harbor: &'static str| {
        let is_chosen = move || chosen.with(|chosen| chosen.as_deref() == Some(harbor));
        let check = icon(CHECK)
            .color(theme::accent)
            .hidden(move || !is_chosen());
        let row = list_row(harbor).trailing(check).on_tap(move || {
            chosen.set(Some(harbor.to_owned()));
            go_back();
        });
        Element::from(row).accessibility_selected(is_chosen)
    };
    page(name)
        .filled_by(scroll().children(HARBORS.map(row)))
        .into()
}
