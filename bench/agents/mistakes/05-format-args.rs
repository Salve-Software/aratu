use aratu::prelude::*;

fn page() -> Element {
    let count = signal(3);
    column().padding(16.0).child(text("{} taps", count.get()))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
