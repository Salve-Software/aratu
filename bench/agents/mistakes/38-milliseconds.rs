use aratu::prelude::*;

fn page() -> Element {
    let is_there = signal(true);
    after(3000, move || is_there.set(false));
    column()
        .padding(16.0)
        .child(show(is_there, || body("Welcome")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
