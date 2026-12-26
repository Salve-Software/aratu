use crate::{
    Align, Element, Headless, Stack, column, list, row, scroll, show, signal, stack, tabs, text,
};

fn rows() -> Element {
    list(100, 50.0, |_| text("Row"))
}

fn middle() -> Element {
    column().center().child(text("Middle").size(50.0, 20.0))
}

fn count(app: &Headless) -> usize {
    app.read().iter().filter(|read| *read == "Row").count()
}

fn is_in_the_middle(app: &Headless) -> bool {
    app.find("Middle").expect("the text").frame == [175.0, 390.0, 50.0, 20.0]
}

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(400.0, 800.0, 1.0, root)
}

#[test]
fn the_root_is_as_large_as_the_window() {
    assert_eq!(count(&open(rows)), 16);
    assert!(is_in_the_middle(&open(middle)));

    let mut app = open(|| scroll().children((0..100).map(|_| text("Row").height(50.0))));
    app.drag([200.0, 700.0], [200.0, 675.0], 0.5);
    app.settle();
    assert_eq!(count(&app), 17, "it scrolls");

    let app = open(|| rows().height(200.0));
    assert_eq!(count(&app), 4, "a size that was given stays");
}

#[test]
fn what_is_longer_than_a_screen_scrolls_in_it() {
    let page = |_| {
        let bar = column().height(50.0).shrink(0.0).child(text("Bar"));
        let rows = (0..100).map(|_| text("Row").height(50.0).shrink(0.0));
        let rows = scroll().flex(1.0).children(rows);
        column().child(bar).child(rows)
    };
    type Page = fn(usize) -> Element;
    let roots: [fn(Page) -> Element; 3] = [
        |page| stack(Stack::new(0), page),
        |page| tabs(signal(0), 1, page),
        |page| page(0),
    ];
    for root in roots {
        let app = &mut open(|| root(page));
        assert_eq!(count(app), 15);
        app.drag([200.0, 700.0], [200.0, 675.0], 0.5);
        app.settle();
        assert_eq!(count(app), 16);
    }
}

#[test]
fn a_screen_is_as_large_as_its_stack_or_its_tabs() {
    let screen = |number: usize| if number == 0 { rows() } else { middle() };
    let screens = Stack::new(0);
    let mut app = open(move || stack(screens, screen));
    assert_eq!(count(&app), 16);
    screens.push(1);
    app.settle();
    assert!(is_in_the_middle(&app));

    let selected = signal(0);
    let mut app = open(move || tabs(selected, 2, screen));
    assert_eq!(count(&app), 16);
    selected.set(1);
    app.settle();
    assert!(is_in_the_middle(&app));
}

#[test]
fn a_list_takes_the_room_that_the_rest_of_its_screen_leaves() {
    let bar = || column().height(50.0).child(text("Bar"));
    let titled = || {
        let title = text("Title").height(50.0);
        column().child(title).child(rows())
    };
    let screens: [(Element, usize); 4] = [
        (column().child(bar()).child(rows()), 15),
        (column().child(bar()).child(rows().fill()), 15),
        (column().child(bar()).child(show(|| true, rows)), 15),
        (column().child(bar()).child(show(|| true, titled)), 14),
    ];
    for (screen, shown) in screens {
        let mut app = open(|| screen);
        assert_eq!(count(&app), shown);
        app.drag([200.0, 700.0], [200.0, 675.0], 0.5);
        app.settle();
        assert_eq!(count(&app), shown + 1, "it scrolls");
    }
}

#[test]
fn a_long_text_wraps_beside_what_has_a_size() {
    let words = "A title that is a lot longer than its line. ".repeat(4);
    let app = open(|| {
        let title = column().child(text("Title")).child(text(words));
        row().child(title).child(text("Edit").size(60.0, 30.0))
    });
    let edit = app.find("Edit").expect("the button");
    assert_eq!(edit.frame, [340.0, 0.0, 60.0, 30.0]);
}

#[test]
fn a_long_address_is_broken_and_a_short_word_is_not() {
    let address = "someone.with.a.long.name@a-company-with-a-longer-one.example.com";
    let app = open(|| {
        let badge = row().size(20.0, 20.0).center().child(text("1280"));
        let contact = row().align(Align::Start);
        contact.child(text(address)).child(badge)
    });
    let frame_of = |label: &str| app.find(label).expect("the text").frame;
    let ([.., width, height], [.., wide, line]) = (frame_of(address), frame_of("1280"));
    assert_eq!([width, height], [380.0, 2.0 * line]);
    assert!(wide > 20.0, "it is in one line, out of its box");
}
