use aratu::prelude::*;

fn page() -> Element {
    let step = signal(0);
    column()
        .padding(16.0)
        .child(match step.get() {
            0 => title("Welcome"),
            _ => "The end",
        })
        .child(button("Next").on_tap(move || step.set(1)))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
