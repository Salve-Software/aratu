use aratu::prelude::*;

fn page() -> Element {
    let is_open = signal(false);
    column()
        .padding(16.0)
        .child(button("Open").on_tap(move || is_open.set(true)))
        .child(sheet(is_open).child(title("Tides")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
