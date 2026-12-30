//! A shopping list in three screens: the app that `docs/GUIDE.md` builds.

mod item;
mod list;
mod settings;
mod store;
#[cfg(test)]
mod tests;
mod widget;
mod words;

use aratu::prelude::*;
use serde::{Deserialize, Serialize};

use widget::to_buy;

aratu::main!(run);
aratu::widgets!(look, to_buy);

pub fn run() -> Result<(), Error> {
    aratu::run(look(), app)
}

fn look() -> Config {
    Config {
        title: words::shopping().into(),
        size: (420.0, 800.0),
        languages: aratu::languages!(),
        ..Theme::default().config()
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Screen {
    List,
    Item(u64),
    Settings,
}

fn app() -> Element {
    widget::keep_up_to_date();
    let screens = Stack::saved("screens", Screen::List);
    on_link(move |link| {
        if let Some(Ok(id)) = link.split("item/").nth(1).map(str::parse) {
            screens.set([Screen::List, Screen::Item(id)]);
        }
    });
    stack(screens, move |screen| match screen {
        Screen::List => list::screen(screens),
        Screen::Item(id) => item::screen(id),
        Screen::Settings => settings::screen(),
    })
}
