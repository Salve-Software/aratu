use aratu::prelude::*;

fn page() -> Element {
    column().padding(16.0).child(
        text("Tides")
            .font_size(28.0)
            .font_weight(700)
            .text_color(Rgba::BLACK),
    )
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
