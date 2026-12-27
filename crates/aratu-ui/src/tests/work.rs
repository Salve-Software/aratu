use crate::{FrameWork, Headless, column, list_of, scroll, signal, text};

const HERE: &str = file!();

fn counts(work: &FrameWork) -> [u32; 3] {
    [work.elements, work.texts, work.closures]
}

#[test]
fn a_frame_tells_what_it_had_to_make() {
    let count = signal(0);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let words = (0..40).map(|number| text(format!("Row {number}")));
        let shown = text(move || format!("{} left", count.get()));
        column().children(words).child(shown)
    });
    let first = app.heaviest_frame();
    assert_eq!(counts(&first), [42, 41, 1]);

    app.advance(0.1);
    assert_eq!(counts(&app.heaviest_frame()), [0; 3], "nothing changed");

    count.set(3);
    app.advance(0.1);
    assert_eq!(counts(&app.heaviest_frame()), [0, 1, 1]);
}

#[test]
fn it_tells_the_lines_that_made_the_most() {
    let rows = line!() + 2;
    let mut app = Headless::new(400.0, 800.0, 1.0, || {
        let rows = (0..30).map(|_| text("Row"));
        column().child(column().children(rows)).child(text("End"))
    });
    let told = app.heaviest_frame().to_string();
    let first = format!("33 elements, 31 texts, 0 closures; elements were made at {HERE}:{rows}:");
    assert!(told.starts_with(&first), "{told}");
    assert!(told.contains("(30), "), "{told}");
}

#[test]
fn the_heaviest_frame_is_the_same_in_each_run() {
    let run = || {
        let mut app = Headless::new(400.0, 800.0, 1.0, || {
            let books = signal((0..10_000).collect::<Vec<u32>>());
            let rows = list_of(
                books,
                |book| *book,
                |book| text(move || format!("Book {}", book.get())),
            );
            column().fill().child(rows.flex(1.0))
        });
        let opens = app.heaviest_frame();
        app.drag([200.0, 700.0], [200.0, 100.0], 0.2);
        app.settle();
        (opens, app.heaviest_frame())
    };
    let (opens, scrolls) = run();
    assert!(opens.elements < 100, "{opens}");
    assert!(scrolls.elements < 20, "{scrolls}");
    for _ in 0..20 {
        assert_eq!(run(), (opens.clone(), scrolls.clone()));
    }
}

#[test]
fn a_page_that_makes_all_of_its_rows_costs_more_for_each() {
    let elements_of = |rows: u32| {
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            scroll().children((0..rows).map(|_| text("Row")))
        });
        app.heaviest_frame().elements
    };
    assert_eq!(elements_of(2_000) - elements_of(1_000), 1_000);
}
