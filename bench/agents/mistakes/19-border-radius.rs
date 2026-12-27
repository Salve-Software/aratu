use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .background(theme::surface)
        .border_radius(12.0)
        .child(title("Tides"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
