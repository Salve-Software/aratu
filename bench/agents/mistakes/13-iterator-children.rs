use aratu::prelude::*;

fn page() -> Element {
    let names = ["Ana", "Bruno", "Clara"];
    column()
        .padding(16.0)
        .gap(8.0)
        .child(names.iter().map(|name| text(*name)))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
