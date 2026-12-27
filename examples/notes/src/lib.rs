//! Notes kept in a database, with a search that follows what is typed.

mod editor;
mod overview;
mod store;
#[cfg(test)]
mod tests;

use aratu::components::Theme;
use aratu::{Config, Element, Error, Stack, given, provide, stack};
use serde::{Deserialize, Serialize};
use support::Arguments;

use store::Notes;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: notes".into(),
        size: (420.0, 800.0),
        ..Theme::default().config()
    };
    options.run(config, app)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Screen {
    Overview,
    Editor(i64),
}

// What another app asks for as it shows this one. `ios` has such an app, in Swift.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Wish {
    search: String,
    picks: bool,
}

fn app() -> Element {
    provide(Notes::open());
    provide(given::<Wish>().unwrap_or_default());
    let screens = Stack::saved("screens", Screen::Overview);
    stack(screens, move |screen| match screen {
        Screen::Overview => overview::screen(screens),
        Screen::Editor(id) => editor::screen(id),
    })
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
