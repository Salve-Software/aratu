//! Starter.

#[cfg(test)]
mod tests;

use aratu::components::{Theme, body, button, title};
use aratu::system::persisted;
use aratu::{Config, Element, Error, column, safe_area};

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let theme = Theme::default();
    let config = Config {
        title: "Starter".into(),
        size: (420.0, 800.0),
        background: theme.light.background,
        dark_background: Some(theme.dark.background),
        ..Config::default()
    };
    aratu::run(config, app)
}

fn app() -> Element {
    let count = persisted("count", 0);
    column()
        .fill()
        .center()
        .gap(24.0)
        .padding_edges(safe_area)
        .child(title("Starter"))
        .child(body(move || format!("Tapped {} times", count.get())))
        .child(button("Tap me").on_tap(move || count.update(|count| *count += 1)))
}
