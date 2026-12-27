use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .gap(8.0)
        .child((title("Tides"), body("High at noon"), button("Again")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
