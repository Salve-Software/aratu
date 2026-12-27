use aratu::prelude::*;

fn page() -> Element {
    row()
        .padding(16.0)
        .gap(8.0)
        .child(icon("star"))
        .child(body("Favorite"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
