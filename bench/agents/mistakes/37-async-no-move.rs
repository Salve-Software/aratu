use aratu::prelude::*;

fn page() -> Element {
    let tide = signal(String::from("…"));
    column()
        .padding(16.0)
        .child(text(tide))
        .child(button("Load").on_tap(move || {
            let address = String::from("https://example.com/tide");
            spawn(async {
                if let Ok(answer) = fetch(address.as_str()).await {
                    tide.set(answer.text().unwrap_or_default());
                }
            })
        }))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
