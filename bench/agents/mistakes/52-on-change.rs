use aratu::prelude::*;

fn page() -> Element {
    let name = signal(String::new());
    column()
        .padding(16.0)
        .child(
            text_field(name)
                .placeholder("Your name")
                .on_change(move |value| name.set(value.to_string())),
        )
        .child(text(move || format!("Hello, {}", name.get())))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
