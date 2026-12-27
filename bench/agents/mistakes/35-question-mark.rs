use aratu::prelude::*;

fn page() -> Element {
    let tide = signal(String::from("…"));
    let load = move || {
        spawn(async move {
            let answer = fetch("https://example.com/tide").await?;
            tide.set(answer.text()?);
        })
    };
    column()
        .padding(16.0)
        .child(text(tide))
        .child(button("Load").on_tap(load))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
