//! Notes kept in a database, with a search that follows what is typed.

mod editor;
mod overview;
mod store;
#[cfg(test)]
mod tests;

use aratu::components::Theme;
use aratu::{Config, Element, Error, Stack, provide, stack};
use serde::{Deserialize, Serialize};
use support::Arguments;

use store::Notes;

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let theme = Theme::default();
    let config = Config {
        title: "Aratu: notes".into(),
        size: (420.0, 800.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    options.run(config, app)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Screen {
    Overview,
    Editor(i64),
}

fn app() -> Element {
    provide(Notes::open());
    let screens = Stack::saved("screens", Screen::Overview);
    stack(screens, move |screen| match screen {
        Screen::Overview => overview::screen(screens),
        Screen::Editor(id) => editor::screen(screens, id),
    })
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
