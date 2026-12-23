//! A gallery of the ready-made components, each beside its code, and two screens made of them.

mod code;
mod form;
mod samples;
mod settings;
#[cfg(test)]
mod tests;

use aratu::components::{
    Theme, body, button, caption, card, heading, list_row, nav_bar, separator, toast,
};
use aratu::{
    Align, Config, Element, Error, Insets, Signal, Stack, column, horizontal_scroll,
    provide_safe_area, row, safe_area, scroll, show, signal, stack, system,
};
use serde::{Deserialize, Serialize};
use support::Arguments;

use samples::Sample;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let theme = Theme::default();
    let config = Config {
        title: "Aratu: components".into(),
        size: (420.0, 860.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    options.run(config, app)
}

type Message = Signal<Option<String>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Screen {
    Gallery,
    Sample(String),
    Form,
    Settings,
}

fn app() -> Element {
    let screens = Stack::saved("screens", Screen::Gallery);
    let message: Message = signal(None);
    let accent = settings::follow_accent();
    let open = stack(screens, move |screen| match screen {
        Screen::Gallery => gallery(screens),
        Screen::Sample(name) => match samples::find(&name) {
            Some(sample) => sample_screen(screens, sample, message),
            None => page(back_bar(screens, &name), body("It is not here anymore.")),
        },
        Screen::Form => page(back_bar(screens, "New account"), form::content(message)),
        Screen::Settings => page(back_bar(screens, "Settings"), settings::content(accent)),
    });
    column().fill().child(open).child(toast(message))
}

fn back_bar(screens: Stack<Screen>, name: &str) -> impl Into<Element> {
    let back = move || {
        screens.pop();
    };
    nav_bar(name.to_owned()).on_back(back)
}

fn page(bar: impl Into<Element>, content: Element) -> Element {
    let inside = content.shrink(0.0).padding_edges(|| {
        let covered = Insets {
            top: 0.0,
            ..safe_area()
        };
        covered + Insets::all(16.0)
    });
    column()
        .fill()
        .child(bar)
        .child(scroll().flex(1.0).child(inside))
}

fn gallery(screens: Stack<Screen>) -> Element {
    let row_to = move |name: &'static str, screen: fn(String) -> Screen| {
        let open = move || screens.push(screen(name.into()));
        list_row(name).chevron().on_tap(open).into()
    };
    let groups = samples::GROUPS.iter().map(|(name, samples)| {
        let rows = samples
            .iter()
            .map(|sample| row_to(sample.name, Screen::Sample));
        group(name, rows)
    });
    let whole = [
        row_to("A form", |_| Screen::Form),
        row_to("A page of settings", |_| Screen::Settings),
    ];
    let content = column()
        .gap(20.0)
        .children(groups.collect::<Vec<_>>())
        .child(group("Screens made of them", whole.into_iter()));
    page(nav_bar("Components"), content)
}

fn group(name: &'static str, rows: impl Iterator<Item = Element>) -> Element {
    column()
        .gap(8.0)
        .child(caption(name).padding_edges(Insets::horizontal(4.0)))
        .child(divided(rows))
}

fn divided(rows: impl Iterator<Item = Element>) -> Element {
    let lines = rows
        .enumerate()
        .flat_map(|(at, row)| [(at > 0).then(separator), Some(row)]);
    card().padding(0.0).gap(0.0).children(lines.flatten())
}

fn sample_screen(screens: Stack<Screen>, sample: Sample, message: Message) -> Element {
    let live = show(
        || true,
        move || {
            provide_safe_area(Insets::default);
            (sample.build)()
        },
    );
    let source = sample.source.replace("pub(crate) ", "");
    let source: &'static str = Box::leak(source.into_boxed_str());
    let copy = move || {
        system::copy(source);
        message.set(Some("Copied".into()));
    };
    let above_code = row()
        .align(Align::Center)
        .child(heading("Code").flex(1.0))
        .child(button("Copy").small().on_tap(copy));
    let content = column()
        .gap(16.0)
        .child(body(sample.summary))
        .child(card().child(live))
        .child(above_code)
        .child(card().child(horizontal_scroll().child(code::code(source.trim_end()))));
    page(back_bar(screens, sample.name), content)
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
