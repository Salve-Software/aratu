//! The words of a row in a column of a column, which stay in line with those of a row right in it.

use crate::{
    Element, Headless, Length, Node, Rgba, Side, column, element_ref, one_of, overlay, row, scroll,
    show, signal,
};

const WIDTH: f32 = 300.0;
const IN_LINE: [f32; 2] = [24.0, WIDTH - 48.0];

fn named(name: &'static str) -> Element {
    let words = row().flex(1.0).accessibility_label(name);
    row().height(30.0).edge_to_edge().child(words)
}

fn line() -> Element {
    named("Words")
}

fn other() -> Element {
    row().height(10.0)
}

fn padded() -> Element {
    column().padding(24.0)
}

fn screen(content: impl FnOnce() -> Element) -> Headless {
    Headless::new(WIDTH, 600.0, 1.0, || column().child(content()))
}

fn words(app: &Headless, name: &str) -> [f32; 2] {
    let [start, _, width, _] = app.find(name).expect("it is there").frame;
    [start, width]
}

type Shape = (&'static str, fn() -> Element);

fn expect_words<const COUNT: usize>(at: [f32; 2], shapes: [Shape; COUNT]) {
    for (name, content) in shapes {
        assert_eq!(words(&screen(content), "Words"), at, "{name}");
    }
}

#[test]
fn words_line_up_in_columns_that_lie_as_their_rows() {
    expect_words(
        IN_LINE,
        [
            ("right in it", || padded().child(line())),
            ("a column", || padded().child(column().child(line()))),
            ("two columns", || {
                padded().child(column().child(column().child(line())))
            }),
            ("beside a title", || {
                padded().child(column().child(other()).child(line()))
            }),
            ("a column that divides rows", || {
                padded().child(column().dividing_rows().child(line()))
            }),
            ("a column in one that divides rows", || {
                padded().child(column().dividing_rows().child(column().child(line())))
            }),
        ],
    );
}

#[test]
fn words_line_up_in_what_comes_later() {
    expect_words(
        IN_LINE,
        [
            ("a show", || {
                padded().child(column().child(show(|| true, line)))
            }),
            ("a show of a show", || {
                padded().child(column().child(show(|| true, || show(|| true, line))))
            }),
            ("an each", || {
                padded().child(column().each_value(|| vec![1], |_| line()))
            }),
            ("an each of a show", || {
                padded().child(column().each_value(|| vec![1], |_| show(|| true, line)))
            }),
            ("a state", || {
                padded().child(one_of(|| true, |_| column().child(line())))
            }),
            ("a state that is a show", || {
                padded().child(one_of(|| true, |_| show(|| true, line)))
            }),
            ("a show in a column that divides rows", || {
                padded().child(column().dividing_rows().child(show(|| true, line)))
            }),
        ],
    );
}

#[test]
fn words_line_up_beside_what_comes_later_in_a_column_of_a_column() {
    let app = screen(|| {
        let rows = column()
            .child(named("One"))
            .child(show(|| true, || named("Two")))
            .child(named("Three"))
            .each_value(|| vec!["Four", "Five"], named)
            .child(named("Six"));
        padded().child(column().child(column().child(rows)))
    });
    for name in ["One", "Two", "Three", "Four", "Five", "Six"] {
        assert_eq!(words(&app, name), IN_LINE, "{name}");
    }
}

#[test]
fn a_padding_set_after_the_children_counts() {
    expect_words(
        IN_LINE,
        [
            ("on a row", || column().child(line()).padding(24.0)),
            ("on a column", || {
                column().child(column().child(line())).padding(24.0)
            }),
            ("on a show", || {
                column().child(show(|| true, line)).padding(24.0)
            }),
            ("on an each", || {
                column().each_value(|| vec![1], |_| line()).padding(24.0)
            }),
            ("over another one", || {
                let rows = column().child(line());
                column().padding(8.0).child(rows).padding(24.0)
            }),
            ("taken away again", || {
                let rows = column().padding(36.0).child(column().child(line()));
                padded().child(rows.padding(0.0))
            }),
        ],
    );
}

#[test]
fn a_padding_that_is_kept_counts_once() {
    expect_words(
        IN_LINE,
        [
            ("one that follows a signal", || {
                let top = signal(10.0);
                padded().padding_top(top).child(column().child(line()))
            }),
            ("one that follows a signal, set later", || {
                let top = signal(10.0);
                padded().child(column().child(line())).padding_top(top)
            }),
            ("beside what comes later", || {
                let rows = column().child(line()).child(show(|| true, other));
                let top = signal(10.0);
                padded().padding_top(top).child(column().child(rows))
            }),
            ("in a reversed column", || {
                padded().reverse().child(column().child(line()))
            }),
            ("in a column that is reversed later", || {
                padded().child(column().child(line())).reverse()
            }),
            ("in one that wraps", || {
                let rows = column().width_fraction(1.0).child(line());
                padded().wrap().child(rows)
            }),
            ("in a scroll", || {
                padded().child(scroll().height(100.0).child(line()))
            }),
            ("in a column that draws", || {
                let boxed = column().background(Rgba::BLACK).child(line());
                padded().child(boxed)
            }),
            ("in a show that draws", || {
                let shown = show(|| true, line).background(Rgba::BLACK);
                padded().child(column().child(shown))
            }),
            ("in a column with a padding above", || {
                padded().child(column().padding_top(8.0).child(line()))
            }),
        ],
    );
}

#[test]
fn words_are_as_wide_as_a_column_with_a_width() {
    expect_words(
        [24.0, 200.0],
        [
            ("a fixed one", || {
                padded().child(column().width(200.0).child(line()))
            }),
            ("one that follows a signal", || {
                let width = signal(200.0);
                padded().child(column().width(width).child(line()))
            }),
            ("that of a show", || {
                let shown = show(|| true, line).width(200.0);
                padded().child(column().child(shown))
            }),
        ],
    );
}

fn pinned_row(_: i32) -> Element {
    line().absolute().inset(0.0)
}

fn pinned_column(_: i32) -> Element {
    column().absolute().inset(0.0).child(line())
}

#[test]
fn what_is_out_of_the_flow_takes_no_padding_of_the_columns_around() {
    expect_words(
        IN_LINE,
        [
            ("a row", || {
                padded().child(column().height(100.0).child(pinned_row(0)))
            }),
            ("a column", || {
                padded().child(column().height(100.0).child(pinned_column(0)))
            }),
            ("a row of an each", || {
                let rows = column().each_value(|| vec![0], pinned_row);
                padded().child(rows.height(100.0))
            }),
            ("a column of an each", || {
                let rows = column().each_value(|| vec![0], pinned_column);
                padded().child(rows.height(100.0))
            }),
            ("a column right in it", || {
                let held = column().absolute().left(24.0).right(24.0);
                padded().height(100.0).child(held.child(line()))
            }),
        ],
    );
    let app = screen(|| padded().child(overlay(|| true, || column().child(line()))));
    assert_eq!(words(&app, "Words"), [0.0, WIDTH], "over the app");
}

#[test]
fn a_show_with_a_padding_gives_it_to_its_rows_wherever_it_is() {
    let shown = || show(|| true, line).padding(24.0);
    expect_words(
        [48.0, WIDTH - 96.0],
        [
            ("in a reversed column", || {
                padded().reverse().child(show(|| true, line).padding(24.0))
            }),
            ("in one whose padding follows a signal", || {
                let around = padded().padding_top(signal(7.0));
                around.child(show(|| true, line).padding(24.0))
            }),
        ],
    );
    let app = screen(|| row().child(shown().flex(1.0)));
    assert_eq!(words(&app, "Words"), IN_LINE, "in a row");
    let held = element_ref();
    let mut app = screen(move || column().reference(held));
    let node = Node::new(shown());
    held.node().expect("it is there").append(node);
    app.settle();
    assert_eq!(words(&app, "Words"), IN_LINE, "in no other");
    node.describe(shown());
    app.settle();
    assert_eq!(words(&app, "Words"), IN_LINE, "described again");
}

#[test]
fn a_width_that_follows_a_signal_may_be_that_of_the_content() {
    let width = signal(Length::Auto);
    let app = screen(|| {
        let rows = column().length(Side::Width, width);
        padded().child(rows.child(line().padding_horizontal(24.0)))
    });
    assert_eq!(words(&app, "Words"), IN_LINE);
}

#[test]
fn a_column_in_between_adds_its_own_padding() {
    let app = screen(|| {
        let rows = column()
            .child(line())
            .child(show(|| true, || named("Later")));
        let inside = column().padding_left(5.0).padding_right(11.0).child(rows);
        padded().child(column().child(inside))
    });
    for name in ["Words", "Later"] {
        assert_eq!(words(&app, name), [29.0, WIDTH - 64.0], "{name}");
    }
}

#[test]
fn rows_that_come_and_go_stay_in_line() {
    let (is_shown, names, left) = (signal(false), signal(vec!["A", "B"]), signal(10));
    let mut app = screen(move || {
        one_of(left, move |left| {
            let shown = move || {
                column()
                    .child(named("Shown"))
                    .each_value(move || names.get(), named)
            };
            let rows = column().child(named("First")).child(show(is_shown, shown));
            let around = column().padding_left(left as f32).padding_right(5.0);
            around.child(column().child(rows))
        })
    });
    for at in 0..24 {
        is_shown.set(at % 4 != 0);
        left.set(10 + at / 5);
        names.set([vec!["A", "B"], vec!["C", "A"], vec![]][at as usize % 3].clone());
        app.settle();
        let start = left.get() as f32;
        let expected = [start, WIDTH - 5.0 - start];
        assert_eq!(words(&app, "First"), expected);
        assert_eq!(app.find("Shown").is_some(), is_shown.get());
        let later = names.get().into_iter().chain(["Shown"]);
        for name in later.filter(|_| is_shown.get()) {
            assert_eq!(words(&app, name), expected, "{name} at step {at}");
        }
    }
}

#[test]
fn rows_of_a_column_that_is_described_again_stay_in_line() {
    let count = signal(1);
    let names = ["One", "Two", "Three"];
    let rows = move |padding: f32| {
        let shown = move || names[..count.get()].to_vec();
        column().padding(padding).each_value(shown, named)
    };
    let held = element_ref();
    let mut app = screen(move || column().reference(held));
    let node = Node::new(rows(24.0));
    held.node().expect("it is there").append(node);
    app.settle();
    assert_eq!(words(&app, "One"), IN_LINE);
    node.describe(rows(40.0));
    count.set(3);
    app.settle();
    assert_eq!(words(&app, "Three"), [40.0, WIDTH - 80.0]);
}

fn nested(depth: u32, shape: u64, own: [f32; 2]) -> Element {
    if depth == 0 {
        return line().padding_left(own[0]).padding_right(own[1]);
    }
    let next = move || nested(depth - 1, shape / 8, own);
    match shape % 8 {
        0 => column().child(show(|| true, next)),
        1 => column().each_value(|| vec![1], move |_| next()),
        2 => one_of(|| true, move |_| column().child(next())),
        3 => column().child(next()).child(show(|| true, other)),
        4 => column().child(show(|| true, other)).child(next()),
        5 => column().each_value(|| vec![1], |_| other()).child(next()),
        6 => column().child(show(|| true, move || show(|| true, next))),
        _ => column().child(next()),
    }
}

#[test]
fn words_in_columns_of_any_shape_are_where_those_right_in_it_are() {
    let mut shape = 7429_u64;
    for case in 0..300 {
        shape = shape
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let bits = shape >> 32;
        let own = [bits % 31, bits / 31 % 31].map(|own| own as f32);
        let [left, right] = [[0.0, 0.0], [0.0, 27.0], [13.0, 0.0], [41.0, 7.0]][case % 4];
        let around = || column().padding_left(left).padding_right(right);
        Headless::set_right_to_left(case % 3 == 0);
        let direct = words(&screen(|| around().child(nested(0, 0, own))), "Words");
        let depth = 1 + case as u32 % 8;
        let inside = words(
            &screen(|| around().child(nested(depth, bits, own))),
            "Words",
        );
        Headless::set_right_to_left(false);
        assert_eq!(
            inside, direct,
            "case {case}, {depth} deep, of shape {bits:o}"
        );
    }
}
