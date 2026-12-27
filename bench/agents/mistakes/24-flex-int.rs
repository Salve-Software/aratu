use aratu::prelude::*;

fn page() -> Element {
    column().padding(16.0).child(
        row()
            .flex(1)
            .justify("space-between")
            .child(body("High"))
            .child(body("Low")),
    )
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
