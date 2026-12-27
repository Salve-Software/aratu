use aratu::prelude::*;

fn page() -> Element {
    let is_asking = signal(false);
    column()
        .padding(16.0)
        .child(button("Delete").on_tap(move || is_asking.set(true)))
        .child(dialog("Delete it?", is_asking))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
