//! Rows and photos that go to the edges of the column around them.

use aratu_shell::Insets;

use crate::{
    Element, Headless, Node, column, element_ref, one_of, row, scroll, show, signal, text,
};

const WIDTH: f32 = 300.0;

fn screen(content: impl FnOnce() -> Element + 'static) -> Headless {
    Headless::new(WIDTH, 600.0, 1.0, move || column().child(content()))
}

fn row_of(name: &'static str) -> Element {
    let row = row().height(50.0).shrink(0.0).padding_horizontal(16.0);
    row.edge_to_edge()
        .accessibility_label(name)
        .child(text(name))
}

fn other(name: &'static str) -> Element {
    row().height(20.0).shrink(0.0).accessibility_label(name)
}

fn frame(app: &Headless, name: &str) -> [f32; 4] {
    app.find(name).expect("it is there").frame
}

fn padded() -> Element {
    column().padding(24.0).gap(10.0)
}

#[test]
fn a_row_goes_over_the_padding_and_its_words_stay_in_line_with_the_rest() {
    let words = signal([0.0; 2]);
    let app = screen(move || {
        let inside = row().flex(1.0).measure(words);
        let row = row().height(50.0).padding_horizontal(16.0).edge_to_edge();
        let row = row.accessibility_label("Row").child(inside);
        padded().child(other("Title")).child(row)
    });
    assert_eq!(frame(&app, "Title"), [24.0, 24.0, WIDTH - 48.0, 20.0]);
    assert_eq!(frame(&app, "Row"), [0.0, 54.0, WIDTH, 50.0]);
    assert_eq!(words.get()[0], WIDTH - 48.0, "as wide as the title");
}

#[test]
fn the_first_and_the_last_row_cover_the_padding_while_they_are_that() {
    let (names, has_title) = (signal(vec!["One", "Two"]), signal(false));
    let mut app = screen(move || {
        let title = show(has_title, || other("Title"));
        let rows = padded().child(title);
        let rows = rows.each_value(move || names.get(), row_of);
        column().child(rows).child(other("After"))
    });
    let tops = |app: &mut Headless, names: &[&str]| {
        app.settle();
        let top = |name: &&str| frame(app, name)[1];
        names.iter().map(top).collect::<Vec<_>>()
    };
    assert_eq!(tops(&mut app, &["One", "Two", "After"]), [0.0, 50.0, 100.0]);
    names.set(vec!["Zero", "One"]);
    assert_eq!(
        tops(&mut app, &["Zero", "One", "After"]),
        [0.0, 50.0, 100.0]
    );
    has_title.set(true);
    assert_eq!(
        tops(&mut app, &["Title", "Zero", "One", "After"]),
        [24.0, 54.0, 104.0, 154.0]
    );
    names.set(Vec::new());
    assert_eq!(tops(&mut app, &["Title", "After"]), [24.0, 68.0]);
}

#[test]
fn a_row_that_is_shown_at_times_goes_to_the_edges_too() {
    let is_there = signal(true);
    let mut app = screen(move || padded().child(show(is_there, || row_of("One"))));
    assert_eq!(frame(&app, "One"), [0.0, 0.0, WIDTH, 50.0]);
    is_there.set(false);
    app.settle();
    is_there.set(true);
    app.settle();
    assert_eq!(frame(&app, "One"), [0.0, 0.0, WIDTH, 50.0]);
}

#[test]
fn a_column_lies_as_the_rows_that_are_shown_in_it() {
    let (is_there, is_hidden) = (signal(false), signal(true));
    let mut app = screen(move || {
        let rows = column().child(row_of("One"));
        let rows = rows.child(show(is_there, || row_of("Two")));
        padded().child(rows.child(other("Three").hidden(is_hidden)))
    });
    for _ in 0..2 {
        assert_eq!(frame(&app, "One"), [0.0, 0.0, WIDTH, 50.0]);
        is_there.set(true);
        app.settle();
        assert_eq!(frame(&app, "Two"), [0.0, 50.0, WIDTH, 50.0]);
        is_hidden.set(false);
        app.settle();
        assert_eq!(frame(&app, "One"), [0.0, 0.0, WIDTH, 50.0], "it stays");
        assert_eq!(frame(&app, "Three"), [24.0, 100.0, WIDTH - 48.0, 20.0]);
        is_there.set(false);
        is_hidden.set(true);
        app.settle();
    }
}

#[test]
fn a_column_of_rows_that_draws_nothing_lies_as_they_do() {
    let app = screen(|| {
        let rows = || column().child(row_of("One")).child(row_of("Two"));
        let seen = rows().padding_top(0.0).border(1.0, crate::Rgba::BLACK);
        let mixed = column().child(row_of("Three")).child(other("Four"));
        let all = padded()
            .child(rows())
            .child(seen.accessibility_label("Box"));
        all.child(mixed)
    });
    assert_eq!(frame(&app, "Two"), [0.0, 50.0, WIDTH, 50.0]);
    assert_eq!(frame(&app, "Box")[..3], [24.0, 110.0, WIDTH - 48.0]);
    assert_eq!(frame(&app, "Three")[0], 0.0);
    assert_eq!(frame(&app, "Four")[0], 24.0, "off the edges");
}

#[test]
fn a_column_that_is_changed_by_hand_lies_as_what_is_in_it() {
    let rows = element_ref();
    let mut app = screen(move || {
        let rows = column().reference(rows).child(row_of("One"));
        padded().child(rows)
    });
    let rows = rows.node().expect("it is mounted");
    for _ in 0..2 {
        assert_eq!(frame(&app, "One")[..2], [0.0, 0.0]);
        let title = Node::new(other("Title"));
        rows.append(title);
        app.settle();
        assert_eq!(frame(&app, "Title")[..2], [24.0, 50.0]);
        assert_eq!(frame(&app, "One")[..2], [0.0, 0.0], "it stays");
        title.remove();
        app.settle();
    }
}

#[test]
fn one_of_some_states_lies_as_what_it_shows() {
    let has_rows = signal(false);
    let mut app = screen(move || {
        let state = move |has_rows| {
            if has_rows {
                column().each_value(|| vec!["One", "Two"], row_of)
            } else {
                other("Nothing")
            }
        };
        padded().child(one_of(has_rows, state))
    });
    for _ in 0..2 {
        assert_eq!(frame(&app, "Nothing")[..2], [24.0, 24.0]);
        has_rows.set(true);
        app.settle();
        assert_eq!(frame(&app, "Two"), [0.0, 50.0, WIDTH, 50.0]);
        has_rows.set(false);
        app.settle();
    }
}

#[test]
fn a_row_keeps_clear_of_what_covers_the_sides() {
    let notch = signal(0.0);
    let mut app = screen(move || {
        let area = move || Insets::horizontal(notch.get());
        let turned = column().child(row_of("Two")).padding_edges(area);
        let rows = column().padding_edges(area).child(row_of("One"));
        column().child(rows).child(turned)
    });
    notch.set(40.0);
    app.settle();
    for name in ["One", "Two"] {
        let [x, _, width, _] = frame(&app, name);
        assert_eq!([x, width], [40.0, WIDTH - 80.0], "{name}");
    }
}

#[test]
fn a_row_keeps_clear_of_what_covers_the_top_and_scrolls_under_it() {
    let bar = signal(0.0);
    let mut app = screen(move || {
        let rows = column().padding(20.0).padding_top(bar).child(row_of("One"));
        let page = scroll().height(200.0).padding(20.0);
        let page = page.padding_top(bar).child(row_of("Two"));
        column().child(rows).child(page)
    });
    bar.set(40.0);
    app.settle();
    assert_eq!(frame(&app, "One")[..3], [20.0, 40.0, WIDTH - 40.0]);
    assert_eq!(frame(&app, "Two")[..3], [0.0, 150.0, WIDTH]);
}

#[test]
fn a_row_goes_to_the_edges_of_a_column_only() {
    let app = screen(|| row().padding(24.0).child(row_of("One").flex(1.0)));
    assert_eq!(frame(&app, "One"), [24.0, 24.0, WIDTH - 48.0, 50.0]);
}

fn words_of(content: impl Fn(Element) -> Element + 'static) -> f32 {
    let words = signal([0.0; 2]);
    let _app = screen(move || {
        let inside = row().flex(1.0).measure(words);
        let row = row().height(50.0).edge_to_edge();
        content(row.accessibility_label("Row").child(inside))
    });
    words.get()[0]
}

#[test]
fn words_line_up_when_the_row_is_in_a_column() {
    let words = words_of(|row| padded().child(other("Title")).child(column().child(row)));
    assert_eq!(words, WIDTH - 48.0, "as wide as the title");
    let words = words_of(|row| padded().child(other("Title")).child(row));
    assert_eq!(words, WIDTH - 48.0, "as it is without the column");
}

#[test]
fn words_line_up_through_columns_that_lie_as_their_rows() {
    let twice = words_of(|row| padded().child(column().child(column().child(row))));
    assert_eq!(twice, WIDTH - 48.0, "two columns");
    let with_title = words_of(|row| padded().child(column().child(other("Title")).child(row)));
    assert_eq!(with_title, WIDTH - 48.0, "beside a title");
    let in_a_box = words_of(|row| {
        let boxed = column().background(crate::Rgba::BLACK).child(row);
        padded().child(boxed)
    });
    assert_eq!(
        in_a_box,
        WIDTH - 48.0,
        "a column that draws stays in the padding"
    );
}

#[test]
fn words_line_up_in_a_column_shown_later() {
    let shown = words_of(|row| {
        let row = std::cell::Cell::new(Some(row));
        padded().child(column().child(show(|| true, move || row.take().unwrap_or_else(crate::row))))
    });
    assert_eq!(shown, WIDTH - 48.0, "a show in a column");
}

#[test]
fn words_line_up_in_one_of_some_states() {
    let words = signal([0.0; 2]);
    let _app = screen(move || {
        let state = move |_: bool| {
            column().each_value(
                || vec!["One"],
                move |name| {
                    let inside = row().flex(1.0).measure(words);
                    row()
                        .height(50.0)
                        .edge_to_edge()
                        .accessibility_label(name)
                        .child(inside)
                },
            )
        };
        padded().child(crate::one_of(|| true, state))
    });
    assert_eq!(words.get()[0], WIDTH - 48.0);
}

#[test]
fn a_row_in_a_column_that_keeps_off_the_edges_keeps_its_words() {
    let scrolls = words_of(|row| padded().child(scroll().height(100.0).child(row)));
    assert_eq!(scrolls, WIDTH - 48.0, "it has the room of the scroll");
    let narrow = words_of(|row| padded().child(column().width(200.0).child(row)));
    assert_eq!(narrow, 200.0, "as wide as its column");
    let padded_above = words_of(|row| padded().child(column().padding_top(8.0).child(row)));
    assert_eq!(padded_above, WIDTH - 48.0);
}

#[test]
fn words_line_up_beside_what_comes_later_in_a_column_of_a_column() {
    let after_a_show = words_of(|row| {
        let inside = column().child(show(|| true, || other("Later"))).child(row);
        padded().child(column().child(inside))
    });
    assert_eq!(after_a_show, WIDTH - 48.0, "after a show");
    let before_a_show = words_of(|row| {
        let inside = column().child(row).child(show(|| true, || other("Later")));
        padded().child(column().child(inside))
    });
    assert_eq!(before_a_show, WIDTH - 48.0, "before a show");
    let after_an_each = words_of(|row| {
        let inside = column()
            .each_value(|| vec![1, 2], |_| other("Later"))
            .child(row);
        padded().child(column().child(inside))
    });
    assert_eq!(after_an_each, WIDTH - 48.0, "after an each");
}
