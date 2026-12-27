use aratu::prelude::*;

fn page() -> Element {
    let is_dark = signal(false);
    column().padding(16.0).child(switch("Dark mode", is_dark))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
