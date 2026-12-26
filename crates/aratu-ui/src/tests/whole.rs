use crate::{Element, Headless, Stack, column, list, scroll, signal, stack, tabs, text};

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
