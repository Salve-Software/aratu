use aratu::prelude::*;

fn page() -> Element {
    let mut name = String::new();
    column().padding(16.0).child(text_field("Name", name))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
