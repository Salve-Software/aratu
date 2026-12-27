//! A shopping list in three screens: the app that `docs/GUIDE.md` builds.

mod item;
mod list;
mod settings;
mod store;
#[cfg(test)]
mod tests;
mod words;

use aratu::prelude::*;
use serde::{Deserialize, Serialize};

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let config = Config {
        title: words::shopping().into(),
        size: (420.0, 800.0),
        languages: aratu::languages!(),
        ..Theme::default().config()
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
        Screen::Item(id) => item::screen(id),
        Screen::Settings => settings::screen(),
    })
}
