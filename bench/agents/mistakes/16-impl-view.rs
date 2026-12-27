use aratu::prelude::*;

fn tide_card(name: &'static str) -> impl View {
    card().child(heading(name))
}

fn page() -> Element {
    column().padding(16.0).child(tide_card("Santos"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
