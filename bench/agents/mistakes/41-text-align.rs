use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(body("High at noon").text_align("center"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
