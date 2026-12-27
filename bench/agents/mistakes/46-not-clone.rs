use aratu::prelude::*;

enum Screen {
    Home,
    About,
}

fn page() -> Element {
    let open = Stack::new(Screen::Home);
    stack(open, |screen| match screen {
        Screen::Home => title("Home"),
        Screen::About => title("About"),
    })
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
