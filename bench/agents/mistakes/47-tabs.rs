use aratu::prelude::*;

fn page() -> Element {
    tab_view(vec![("Home", title("Home")), ("Search", title("Search"))])
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
