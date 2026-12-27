use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .background("#1e293b")
        .child(title("Tides"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
