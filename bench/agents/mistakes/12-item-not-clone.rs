use aratu::prelude::*;

struct Book {
    id: u32,
    title: String,
}

fn page() -> Element {
    let books = signal(vec![
        Book {
            id: 1,
            title: "Dune".into(),
        },
        Book {
            id: 2,
            title: "Emma".into(),
        },
    ]);
    list_of(
        books,
        |book| book.id,
        |book| list_row(move || book.get().title).into(),
    )
    .flex(1.0)
}

fn main() -> Result<(), Error> {
    run(Config::default(), page)
}
