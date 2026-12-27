use aratu::prelude::*;

fn page() -> Element {
    let is_open = signal(false);
    column()
        .padding(16.0)
        .child(button("Open").on_tap(move |_| is_open.set(true)))
        .child(show(is_open, || body("Here it is")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
