use aratu::prelude::*;

fn page() -> Element {
    column()
        .padding(16.0)
        .child(row().width("100%").height(4.0).background(theme::accent))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
