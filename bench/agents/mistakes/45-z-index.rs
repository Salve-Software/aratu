use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(title("Tides"))
        .child(row().z_index(2).child(badge(3)))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
