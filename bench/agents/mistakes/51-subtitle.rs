use aratu::prelude::*;

fn page() -> Element {
    column().padding(16.0).child(
        list_row("Dune")
            .subtitle("Frank Herbert")
            .trailing("412 pages"),
    )
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
