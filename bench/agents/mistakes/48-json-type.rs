use aratu::prelude::*;

struct Tide {
    height: f32,
}

fn page() -> Element {
    let height = signal(0.0_f32);
    let load = move || {
        spawn(async move {
            if let Ok(answer) = fetch("https://example.com/tide").await {
                if let Ok(tide) = answer.json::<Tide>() {
                    height.set(tide.height);
                }
            }
        })
    };
    column()
        .padding(16.0)
        .child(text(height))
        .child(button("Load").on_tap(load))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
