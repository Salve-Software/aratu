use aratu::prelude::*;

#[derive(Clone, Debug, PartialEq)]
enum Sky {
    Sunny,
    Cloudy,
}

fn page() -> Element {
    let sky = signal(Sky::Sunny);
    column()
        .padding(16.0)
        .child(text(sky))
        .child(button("Change").on_tap(move || sky.set(Sky::Cloudy)))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
