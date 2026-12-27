use aratu::prelude::*;

fn page() -> Element {
    let shown = signal(0.0);
    animate(shown, 1.0, 300);
    column().padding(16.0).opacity(shown).child(title("Tides"))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
