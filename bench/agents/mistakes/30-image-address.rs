use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(image("https://example.com/cover.jpg").size(120.0, 180.0))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
