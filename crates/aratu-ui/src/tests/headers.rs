//! Headers of lists that change: at the top while their rows go by, and across the columns of a grid.

use crate::{Element, Headless, Signal, column, list, list_of, measured_list, row, signal, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Entry {
    Head(u32),
    Item(u32),
}

type Entries = Signal<Vec<Entry>>;

const HEAD: f32 = 24.0;
const ITEM: f32 = 40.0;

fn sections(sizes: &[u32]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (section, size) in (0..).zip(sizes) {
        entries.push(Entry::Head(section));
        entries.extend((0..*size).map(|item| Entry::Item(section * 1_000 + item)));
    }
    entries
}

fn entry(entry: Signal<Entry>) -> Element {
    match entry.get_untracked() {
        Entry::Head(section) => row()
            .height(HEAD)
            .child(text(format!("Section {section}")).font_size(12.0)),
        Entry::Item(item) => column()
            .height(ITEM)
            .accessibility_label(format!("Item {item}")),
    }
}

fn shown(entries: Entries, position: Signal<f64>) -> Element {
    let is_header = move |index: usize| {
        entries.with(|entries| matches!(entries.get(index), Some(Entry::Head(_))))
    };
    let list = list_of(entries, |entry| *entry, entry);
    let list = list.headers(is_header).sticky_headers();
    list.position(position).fill()
}

fn open(entries: Entries, position: Signal<f64>) -> Headless {
    let mut app = Headless::new(300.0, 400.0, 1.0, move || shown(entries, position));
    app.settle();
    app
}

fn frame(app: &Headless, label: &str) -> Option<[f32; 4]> {
    let read = app.elements().into_iter();
    let mut frames = read.filter(|read| read.label == label);
    let first = frames.next().map(|read| read.frame);
    assert!(frames.next().is_none(), "{label} is read more than once");
    first
}

fn place(app: &Headless, label: &str) -> Option<[f32; 2]> {
    frame(app, label).map(|[_, top, _, height]| [top, height])
}

fn scroll(app: &mut Headless, position: Signal<f64>, to: f64) {
    position.set(to);
    app.settle();
}

#[test]
fn the_header_of_measured_rows_stays_until_the_next_one_comes() {
    let (entries, position) = (signal(sections(&[8, 8, 8, 30])), signal(0.0));
    let mut app = open(entries, position);
    let section = f64::from(HEAD + 8.0 * ITEM);
    scroll(&mut app, position, 100.0);
    assert_eq!(place(&app, "Section 0"), Some([0.0, HEAD]));
    scroll(&mut app, position, section - 10.0);
    assert_eq!(place(&app, "Section 1"), Some([10.0, HEAD]));
    assert_eq!(place(&app, "Section 0"), Some([0.0, 10.0]), "half gone");
    scroll(&mut app, position, section + 50.0);
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    assert_eq!(place(&app, "Section 0"), None);
}

#[test]
fn a_header_that_was_never_in_sight_is_as_tall_as_it_is() {
    let (entries, position) = (signal(sections(&[3, 400])), signal(0.0));
    let mut app = open(entries, position);
    scroll(&mut app, position, 12_000.0);
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    assert_eq!(place(&app, "Section 0"), None);
}

#[test]
fn the_header_at_the_top_goes_with_its_rows_as_others_come_and_go() {
    let (entries, position) = (signal(sections(&[4, 60, 4])), signal(0.0));
    let mut app = open(entries, position);
    scroll(&mut app, position, 1_000.0);
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    let first = app.read()[1].clone();

    entries.update(|entries| drop(entries.drain(1..4)));
    app.settle();
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    assert_eq!(app.read()[1], first, "nothing moved");
    entries.update(|entries| entries.insert(0, Entry::Item(77)));
    app.settle();
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));

    entries.update(|entries| entries.retain(|entry| *entry != Entry::Head(1)));
    app.settle();
    assert_eq!(place(&app, "Section 1"), None);
    assert_eq!(place(&app, "Section 0"), Some([0.0, HEAD]), "all are its");
    entries.set(Vec::new());
    app.settle();
    assert!(app.read().is_empty(), "{:?}", app.read());
    entries.set(sections(&[2]));
    app.settle();
    assert_eq!(place(&app, "Section 0"), Some([0.0, HEAD]));
}

#[test]
fn a_header_at_the_top_that_opens_leaves_its_row_as_tall_as_it_is() {
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let line = |index: Signal<usize>| {
            let is_open = signal(false);
            let name = move || format!("Row {}", index.get());
            let height = move || if is_open.get() { 90.0 } else { 30.0 };
            let line = column().height(height).accessibility_label(name);
            line.on_tap(move || is_open.set(true))
        };
        let list = measured_list(100, 50.0, line).headers(|index| index % 10 == 0);
        list.sticky_headers().position(position).fill()
    });
    scroll(&mut app, position, 40.0);
    assert_eq!(place(&app, "Row 0"), Some([0.0, 30.0]));
    app.tap("Row 0");
    app.settle();
    assert_eq!(place(&app, "Row 0"), Some([0.0, 90.0]));
    assert_eq!(place(&app, "Row 4"), Some([80.0, 30.0]), "the rows stay");
    assert_eq!(position.get(), 40.0);
    scroll(&mut app, position, 0.0);
    assert_eq!(place(&app, "Row 1"), Some([30.0, 30.0]));
}

#[test]
fn which_rows_are_headers_may_change() {
    let (every, position) = (signal(10_usize), signal(0.0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let line = |index: Signal<usize>| {
            let name = move || format!("Row {}", index.get());
            column().accessibility_label(name)
        };
        let list = list(100, 30.0, line).headers(move |index| index % every.get() == 0);
        list.sticky_headers().position(position).fill()
    });
    scroll(&mut app, position, 17.0 * 30.0);
    assert_eq!(place(&app, "Row 10"), Some([0.0, 30.0]));
    every.set(4);
    app.settle();
    assert_eq!(place(&app, "Row 10"), None);
    assert_eq!(place(&app, "Row 16"), Some([0.0, 30.0]));
}

#[test]
fn headers_take_whole_lines_of_a_grid_and_stay_at_the_top_of_it() {
    let (entries, position) = (signal(sections(&[7, 100, 5])), signal(0.0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        shown(entries, position).columns(3).gap(6.0)
    });
    app.settle();
    let item = |line: usize, column: usize| {
        let top = HEAD + 6.0 + line as f32 * (ITEM + 6.0);
        Some([column as f32 * 102.0, top, 96.0, ITEM])
    };
    assert_eq!(frame(&app, "Item 0"), item(0, 0));
    assert_eq!(frame(&app, "Item 2"), item(0, 2));
    assert_eq!(frame(&app, "Item 6"), item(2, 0));
    let section = HEAD + 3.0 * (ITEM + 6.0) + 6.0;
    let next = frame(&app, "Section 1").expect("the next header");
    assert_eq!((next[0], next[1]), (0.0, section));
    let below = section + HEAD + 6.0;
    assert_eq!(frame(&app, "Item 1000"), Some([0.0, below, 96.0, ITEM]));

    scroll(&mut app, position, 700.0);
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    entries.update(|entries| entries.insert(1, Entry::Item(500)));
    entries.update(|entries| entries.insert(1, Entry::Item(501)));
    app.settle();
    assert_eq!(place(&app, "Section 1"), Some([0.0, HEAD]));
    scroll(&mut app, position, f64::MAX);
    let last = frame(&app, "Item 2004").expect("the last one");
    assert_eq!(last, [102.0, 400.0 - ITEM, 96.0, ITEM]);
}

#[test]
fn a_screen_reader_is_told_the_line_and_the_column_of_each_cell() {
    let (entries, position) = (signal(sections(&[4, 100])), signal(0.0));
    let grid = move || shown(entries, position).columns(3);
    let mut app = Headless::new(300.0, 400.0, 1.0, grid);
    app.settle();
    let read = app.elements();
    let table = read.iter().find_map(|read| read.scroll);
    let table = table.map(|list| (list.rows, list.columns));
    assert_eq!(table, Some((Some(1 + 2 + 1 + 34), 3)));
    let cell = |label: &str| {
        let read = read.iter().find(|read| read.label == label);
        read.map(|read| (read.index, read.column))
    };
    assert_eq!(cell("Section 0"), Some((Some(0), None)));
    assert_eq!(cell("Item 2"), Some((Some(1), Some(2))));
    assert_eq!(cell("Item 3"), Some((Some(2), Some(0))));
    assert_eq!(cell("Section 1"), Some((Some(3), None)));
    assert_eq!(cell("Item 1001"), Some((Some(4), Some(1))));
}
