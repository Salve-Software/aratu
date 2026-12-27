use aratu::prelude::*;

fn page() -> Element {
    let volume = signal(50.0);
    column().padding(16.0).child(slider(volume, 0.0, 100.0))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
