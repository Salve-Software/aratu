use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16)
        .gap(8.0)
        .child(text("Tides").font_size(20.0))
        .child(body("High at noon"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
