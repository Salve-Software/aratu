use aratu::prelude::*;

fn page() -> Element {
    let is_dark = color_scheme() == ColorScheme::Dark;
    column()
        .padding(16.0)
        .background(if is_dark { Rgba::BLACK } else { Rgba::WHITE })
        .child(title("Tides"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
