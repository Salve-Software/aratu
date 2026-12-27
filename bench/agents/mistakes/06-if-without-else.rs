use aratu::prelude::*;

fn page() -> Element {
    let is_done = signal(false);
    column()
        .padding(16.0)
        .child(checkbox("Done", is_done))
        .child(if is_done.get() {
            text("Well done")
        })
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
