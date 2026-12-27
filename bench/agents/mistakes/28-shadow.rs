use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(card().shadow(8.0).child(title("Tides")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
