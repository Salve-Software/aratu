use aratu_components::{
    empty_state, error_state, list_row, loading_state, nav_bar, refreshable, text_field,
};
use aratu_ui::{
    Appearance, Element, Headless, Icon, Role, column, one_of, row, scroll, show, signal,
};

use crate::Done;
use crate::ink::{contrast, frame, middle};
use crate::phone::{SMALL, USUAL, enlarge, open};

const BOX: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M4 4H20V20H4Z"/></svg>"##);
const LONG: &str = "Add the one that you are reading, and keep track of the page that you are on.";

fn no_books(done: Done) -> Element {
    empty_state("No books yet")
        .icon(BOX)
        .message(LONG)
        .action("Add a book", done.tell("add"))
        .into()
}

fn bottom([_, y, _, height]: [f32; 4]) -> f32 {
    y + height
}

#[test]
fn an_empty_state_is_in_the_middle_of_what_a_bar_leaves() {
    let done = Done::new();
    let mut app = open(USUAL, move || {
        column().child(nav_bar("Books")).child(no_books(done))
    });
    let read = ["Books", "No books yet", LONG, "Add a book"];
    assert_eq!(app.read(), read);
    let title = app.find("No books yet").expect("the title");
    assert_eq!(title.role, Role::Header);
    for label in &read[1..] {
        let [x, _] = middle(frame(&app, label));
        assert!((x - 195.0).abs() <= 1.0, "{label} is at {x}");
    }
    let (top, end) = (title.frame[1] - 64.0, bottom(frame(&app, "Add a book")));
    let (above, below) = (top - 59.0 - 52.0, 844.0 - 34.0 - end);
    assert!(
        (above - below).abs() <= 4.0,
        "{above} over it, {below} under"
    );
    app.tap("Add a book");
    assert_eq!(done.get(), ["add"]);
}

#[test]
fn an_empty_state_that_does_not_fit_is_scrolled() {
    let done = Done::new();
    let mut app = open(SMALL, move || {
        column().child(nav_bar("Books")).child(no_books(done))
    });
    enlarge(&mut app, 2.0);
    app.set_size(568.0, 320.0);
    app.settle();
    assert!(app.find("No books yet").is_some(), "it begins at its top");
    app.drag([200.0, 300.0], [200.0, 60.0], 0.3);
    app.drag([200.0, 300.0], [200.0, 60.0], 0.3);
    app.settle();
    app.tap("Add a book");
    assert_eq!(done.get(), ["add"]);
}

#[test]
fn an_empty_state_is_over_the_keyboard() {
    let words = signal(String::new());
    let mut app = open(USUAL, move || {
        let search = text_field(words).label("Search");
        column()
            .child(nav_bar("Books"))
            .child(row().padding(16.0).child(Element::from(search).flex(1.0)))
            .child(empty_state("Nothing found").message("Try other words."))
    });
    let before = frame(&app, "Nothing found")[1];
    app.tap("Search");
    app.settle();
    assert!(app.is_keyboard_shown());
    let now = bottom(frame(&app, "Try other words."));
    assert!(now <= 844.0 - 336.0 && frame(&app, "Nothing found")[1] < before);
}

#[test]
fn an_empty_state_in_a_scroll_has_its_height_and_moves_with_it() {
    let mut app = open(USUAL, || {
        let rows = (0..30).map(|at| Element::from(list_row(format!("Row {at}"))));
        let none = show(true, || {
            empty_state("No more").message("That is all.").into()
        });
        scroll().children(rows).child(none)
    });
    for _ in 0..3 {
        app.drag([200.0, 700.0], [200.0, 100.0], 0.3);
        app.settle();
    }
    let place = middle(frame(&app, "That is all."));
    let before = frame(&app, "Row 29")[1];
    app.drag(place, [place[0], place[1] + 80.0], 1.0);
    app.settle();
    let moved = frame(&app, "Row 29")[1] - before;
    assert!(moved > 50.0, "the page moved by {moved}");
}

#[test]
fn a_state_with_nothing_in_it_can_be_pulled_to_load_again() {
    let (is_loading, done) = (signal(false), Done::new());
    let mut app = open(USUAL, move || {
        let none = error_state("Cannot reach the server").into();
        refreshable(none, is_loading, done.tell("load")).into()
    });
    assert_eq!(app.read(), ["Cannot reach the server"]);
    app.drag([200.0, 300.0], [200.0, 500.0], 0.4);
    assert_eq!((done.get(), is_loading.get()), (vec!["load"], true));
}

#[test]
fn a_loading_state_says_so_once() {
    let says = |state: fn() -> Element| open(USUAL, state).read();
    assert_eq!(says(|| loading_state().into()), ["Loading"]);
    let with_words = says(|| loading_state().message("Loading your harbors…").into());
    assert_eq!(with_words, ["Loading your harbors…"]);
}

#[test]
fn a_page_goes_from_one_state_to_another() {
    #[derive(Clone, Copy, PartialEq)]
    enum Books {
        Loading,
        Failed,
        There,
    }
    let books = signal(Books::Loading);
    let mut app = open(USUAL, move || {
        let load = move || books.set(Books::Loading);
        one_of(
            move || books.get(),
            move |books| match books {
                Books::Loading => loading_state().into(),
                Books::Failed => error_state("No answer").action("Try again", load).into(),
                Books::There => column().child(list_row("Emma")),
            },
        )
    });
    let read = |app: &Headless| app.read().join(", ");
    assert_eq!(read(&app), "Loading");
    books.set(Books::Failed);
    app.settle();
    assert_eq!(read(&app), "No answer, Try again");
    app.tap("Try again");
    assert_eq!(read(&app), "Loading", "it is there at once");
    books.set(Books::There);
    app.settle();
    assert_eq!(read(&app), "Emma");
}

#[test]
fn an_empty_state_can_be_read_in_light_and_dark() {
    let mut app = open(USUAL, || no_books(Done::new()));
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        for label in ["No books yet", LONG, "Add a book"] {
            let place = frame(&app, label);
            let contrast = contrast(&mut app, place);
            assert!(contrast >= 4.5, "{label}: {contrast} in {appearance:?}");
        }
    }
}
