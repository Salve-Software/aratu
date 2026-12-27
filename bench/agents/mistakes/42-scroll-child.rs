use aratu::prelude::*;

fn page() -> Element {
    scroll(
        column()
            .padding(16.0)
            .child(title("Tides"))
            .child(body("High at noon")),
    )
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
