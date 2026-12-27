use aratu::prelude::*;

#[derive(Clone, PartialEq)]
enum Screen {
    Home,
    Book(u32),
}

fn page() -> Element {
    let open = Stack::new(Screen::Home);
    stack(open.clone(), move |screen| match screen {
        Screen::Home => {
            let open = open.clone();
            button("Dune")
                .on_tap(move || open.navigate(Screen::Book(1)))
                .into()
        }
        Screen::Book(id) => body(format!("Book {id}")),
    })
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
