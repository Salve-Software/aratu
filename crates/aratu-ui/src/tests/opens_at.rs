use crate::{
    Element, Headless, Signal, horizontal_scroll, list, list_of, measured_list, scroll, signal,
    text,
};

const PAGES: usize = 12;
const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 200.0;

fn page(number: impl Fn() -> usize + 'static) -> Element {
    text(move || format!("Page {}", number()))
        .size(WIDTH, HEIGHT)
        .shrink(0.0)
}

fn numbered(at: Signal<usize>) -> Element {
    page(move || at.get())
}

fn of_items(count: usize) -> Element {
    list_of(signal((0..count).collect::<Vec<_>>()), |at| *at, numbered)
}

fn reads(app: &Headless, pages: &[usize]) -> bool {
    app.read()
        == pages
            .iter()
            .map(|at| format!("Page {at}"))
            .collect::<Vec<_>>()
}

#[test]
fn what_scrolls_opens_at_its_end_also_if_nobody_knows_yet_where_that_is() {
    type Kind = (&'static str, fn() -> Element);
    let kinds: [Kind; 8] = [
        ("scroll", || {
            scroll().children((0..PAGES).map(|at| page(move || at)))
        }),
        ("sideways", || {
            horizontal_scroll().children((0..PAGES).map(|at| page(move || at)))
        }),
        ("list", || list(PAGES, HEIGHT, numbered)),
        ("list sideways", || {
            list(PAGES, WIDTH, numbered).horizontal()
        }),
        ("measured", || measured_list(PAGES, 40.0, numbered)),
        ("measured sideways", || {
            measured_list(PAGES, 40.0, numbered).horizontal()
        }),
        ("of items", || of_items(PAGES)),
        ("of items sideways", || of_items(PAGES).horizontal()),
    ];
    for (name, build) in kinds {
        for is_paged in [false, true] {
            let position = signal(f64::MAX);
            let mut app = Headless::new(WIDTH, HEIGHT, 2.0, move || {
                let pages = build().fill().position(position);
                if is_paged { pages.paged() } else { pages }
            });
            assert!(reads(&app, &[PAGES - 1]), "{name}: {:?}", app.read());
            position.set(0.0);
            app.settle();
            assert!(reads(&app, &[0]), "{name}: {:?}", app.read());
            position.set(f64::MAX);
            app.settle();
            assert!(reads(&app, &[PAGES - 1]), "{name}: {:?}", app.read());
        }
    }
}

#[test]
fn a_list_opens_as_far_as_it_was_though_its_rows_were_thought_to_be_lower() {
    let position = signal(1_400.0);
    let rows = move || {
        measured_list(PAGES, 40.0, numbered)
            .fill()
            .position(position)
    };
    let app = Headless::new(WIDTH, HEIGHT, 2.0, rows);
    assert_eq!(position.get(), 1_400.0, "{:?}", app.read());
}

#[test]
fn what_opened_at_its_end_stays_as_more_comes_after_it() {
    let (items, position) = (signal((0..PAGES).collect::<Vec<_>>()), signal(f64::MAX));
    let rows = move || list_of(items, |at| *at, numbered).fill().position(position);
    let mut app = Headless::new(WIDTH, HEIGHT, 2.0, rows);
    items.update(|items| items.extend(PAGES..2 * PAGES));
    app.settle();
    assert!(reads(&app, &[PAGES - 1]), "{:?}", app.read());
}
