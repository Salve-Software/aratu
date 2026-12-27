use aratu::prelude::*;

#[derive(Clone, Default, PartialEq)]
struct Settings {
    is_metric: bool,
    harbor: String,
}

fn page() -> Element {
    let settings = persisted("settings", Settings::default());
    column()
        .padding(16.0)
        .child(text(move || settings.get().harbor))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
