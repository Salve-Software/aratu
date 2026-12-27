//! Starter.

#[cfg(test)]
mod tests;

use aratu::prelude::*;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let config = Config {
        title: "Starter".into(),
        size: (420.0, 800.0),
        languages: aratu::languages!(),
        ..Theme::default().config()
    };
    aratu::run(config, app)
}

fn app() -> Element {
    let count = persisted("count", 0);
    column()
        .center()
        .gap(24.0)
        .padding_edges(safe_area)
        .child(title("Starter"))
        .child(body(move || format!("Tapped {} times", count.get())))
        .child(button("Tap me").on_tap(move || count.update(|count| *count += 1)))
}
