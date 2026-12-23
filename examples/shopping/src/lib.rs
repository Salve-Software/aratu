//! A shopping list in three screens: the app that `docs/GUIDE.md` builds.

mod item;
mod list;
mod settings;
mod store;
#[cfg(test)]
mod tests;

use aratu::components::Theme;
use aratu::{Config, Element, Error, Stack, stack};
use serde::{Deserialize, Serialize};

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let theme = Theme::default();
    let config = Config {
        title: "Shopping".into(),
        size: (420.0, 800.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    aratu::run(config, app)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Screen {
    List,
    Item(u64),
    Settings,
}

fn app() -> Element {
    let screens = Stack::saved("screens", Screen::List);
    stack(screens, move |screen| match screen {
        Screen::List => list::screen(screens),
        Screen::Item(id) => item::screen(screens, id),
        Screen::Settings => settings::screen(screens),
    })
}
