use aratu::prelude::*;

fn page() -> Element {
    let count = signal(0);
    column()
        .padding(16.0)
        .child(text(count))
        .child(button("Add").on_tap(move || count.update(|count| count + 1)))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
