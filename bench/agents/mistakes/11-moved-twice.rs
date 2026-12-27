use aratu::prelude::*;

fn page() -> Element {
    let name = String::from("Ana");
    let greeting = signal(String::new());
    column()
        .padding(16.0)
        .child(text(greeting))
        .child(button("Hello").on_tap(move || greeting.set(format!("Hello, {name}"))))
        .child(button("Goodbye").on_tap(move || greeting.set(format!("Goodbye, {name}"))))
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
