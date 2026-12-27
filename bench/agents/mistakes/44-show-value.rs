use aratu::prelude::*;

fn page() -> Element {
    let is_open = signal(false);
    column()
        .padding(16.0)
        .child(checkbox("More", is_open))
        .child(show(is_open, body("Low at six")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
