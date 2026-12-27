use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(button("Save").on_tap(|| toast("Saved")))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
