//! Rows in a card: from edge to edge, with a line that begins at the words.

use aratu_components::{
    avatar, card, context_menu, heading, list_row, menu_item, separator, swipe_action, swipeable,
    theme,
};
use aratu_ui::{
    Appearance, Element, Headless, Icon, Signal, column, list, one_of, row, show, signal,
};

use crate::ink::{bounds, frame};
use crate::phone::{SMALL, USUAL, enlarge, open};

const SQUARE: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M4 4H20V20H4Z"/></svg>"##);
const TOP: f32 = 80.0;
const LEFT: f32 = 20.0;
const WIDTH: f32 = 350.0;

fn screen(card: impl FnOnce() -> Element + 'static) -> Headless {
    open(USUAL, move || {
        let content = column().padding(LEFT).padding_top(TOP).gap(16.0);
        content.child(card()).child(heading("After"))
    })
}

fn row_of(name: &'static str) -> Element {
    let row = list_row(name).on_tap(|| {});
    Element::from(row).accessibility_label(name)
}

// Where the line at this height begins and ends. Its color is that of the border of the card.
fn line_at(app: &mut Headless, y: f32) -> Option<[f32; 2]> {
    line_between(app, y, 1.0)
}

fn line_between(app: &mut Headless, y: f32, from_the_sides: f32) -> Option<[f32; 2]> {
    let border = theme::border().0;
    let width = WIDTH - 2.0 * from_the_sides;
    let inside = [LEFT + from_the_sides, y, width, 1.0];
    let [x, _, width, _] = bounds(app, inside, |pixel| pixel == border)?;
    Some([x, x + width])
}

fn has_line_under_its_border(app: &mut Headless) -> bool {
    line_between(app, TOP + 1.0, 30.0).is_some()
}

#[test]
fn rows_fill_a_card_from_edge_to_edge() {
    let app = screen(|| card().child(row_of("One")).child(row_of("Two")));
    let [one, two] = ["One", "Two"].map(|name| frame(&app, name));
    assert_eq!(one, [LEFT, TOP, WIDTH, 52.0]);
    assert_eq!(two, [LEFT, TOP + 52.0, WIDTH, 52.0]);
    assert_eq!(
        frame(&app, "After")[1],
        TOP + 104.0 + 16.0,
        "with no padding under them"
    );
}

#[test]
fn a_list_that_mounts_what_is_in_sight_keeps_the_gap_between_its_rows() {
    let app = open(USUAL, || {
        let row_of = |at: Signal<usize>| list_row(move || format!("Row {}", at.get()));
        list(40, 52.0, move |at| row_of(at).into()).gap(8.0)
    });
    let [first, second] = ["Row 1", "Row 2"].map(|name| frame(&app, name)[1]);
    assert_eq!((second - first).round(), 60.0);
}

#[test]
fn a_line_between_rows_begins_at_the_words() {
    for scale in [1.0, 2.0] {
        let mut app = screen(|| {
            let ana = list_row("Ana").leading(avatar("Ana Ribeiro"));
            let share = list_row("Share").icon(SQUARE);
            let rows = [list_row("One"), list_row("Two"), share, ana];
            card().children(rows)
        });
        enlarge(&mut app, scale);
        app.settle();
        assert!(!has_line_under_its_border(&mut app));
        let mut y = TOP;
        for name in ["One", "Two", "Share", "Ana"] {
            let [x, title, _, height] = frame(&app, name);
            if y > TOP {
                let [start, end] = line_at(&mut app, y).expect("a line over the row");
                assert!((start - x).abs() < 0.4, "{name}: {start} and not {x}");
                assert_eq!(end, LEFT + WIDTH - 1.0, "{name}");
            }
            y = (2.0 * title + height - y).round();
        }
    }
}

#[test]
fn the_first_row_has_no_line_also_if_another_was_there_before() {
    let has_first = signal(true);
    let mut app = screen(move || {
        let first = show(has_first, || row_of("One"));
        card()
            .child(first)
            .child(row_of("Two"))
            .child(row_of("Three"))
    });
    has_first.set(false);
    app.settle();
    assert_eq!(frame(&app, "Two")[1], TOP);
    assert!(!has_line_under_its_border(&mut app));
    assert!(line_at(&mut app, TOP + 52.0).is_some(), "before the third");
}

#[test]
fn the_lines_of_a_card_follow_dark_mode() {
    let mut app = screen(|| card().child(row_of("One")).child(row_of("Two")));
    app.set_appearance(Appearance::Dark);
    app.settle();
    let [start, _] = line_at(&mut app, TOP + 52.0).expect("a line in the dark color");
    assert!((start - LEFT - 16.0).abs() < 0.5);
}

#[test]
fn rows_that_come_later_have_their_lines() {
    let names = signal(vec!["One"]);
    let mut app = screen(move || card().each_value(move || names.get(), row_of));
    names.set(vec!["Zero", "One", "Two"]);
    app.settle();
    let lines = [1, 2].map(|at| line_at(&mut app, TOP + 52.0 * at as f32).is_some());
    assert_eq!((frame(&app, "Zero")[1], lines), (TOP, [true, true]));
    let corner = [LEFT + WIDTH - 8.0, TOP, 8.0, 1.0];
    let ink = bounds(&mut app, corner, |pixel| pixel == theme::border().0);
    assert_eq!(
        ink, None,
        "the line of the first one is past the round corner"
    );
}

#[test]
fn what_is_no_row_keeps_the_padding_of_the_card() {
    let mut app = screen(|| {
        let card = card().child(heading("Boats")).child(row_of("One"));
        card.child(heading("Two of three"))
    });
    let [x, y, _, height] = frame(&app, "Boats");
    assert_eq!([x, y], [LEFT + 16.0, TOP + 16.0]);
    let row = frame(&app, "One");
    let gaps = [
        row[1] - y - height,
        frame(&app, "Two of three")[1] - row[1] - 52.0,
    ];
    assert_eq!((row[0], gaps.map(f32::round)), (LEFT, [12.0, 12.0]));
    assert_eq!(line_at(&mut app, row[1]), None, "under a title");
}

#[test]
fn a_card_with_lines_put_in_by_hand_has_no_others() {
    let mut app = screen(|| {
        let card = card().padding(0.0).gap(0.0);
        let card = card.child(row_of("One")).child(separator());
        card.child(row_of("Two"))
    });
    assert_eq!(frame(&app, "Two"), [LEFT, TOP + 53.0, WIDTH, 52.0]);
    let whole = Some([LEFT + 1.0, LEFT + WIDTH - 1.0]);
    assert_eq!(line_at(&mut app, TOP + 52.0), whole);
    assert_eq!(line_at(&mut app, TOP + 53.0), None);
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn a_row_to_swipe_or_to_hold_goes_to_the_edges_with_its_line() {
    let mut app = screen(|| {
        let swiped = swipeable(list_row("One").icon(SQUARE).subtitle("Text"));
        let swiped = swiped.trailing(swipe_action("Delete", || {}));
        let held = context_menu(list_row("Two")).items([menu_item("Rename", || {})]);
        card().child(row_of("Zero")).child(swiped).child(held)
    });
    let [one, two] = ["One", "Two"].map(|name| frame(&app, name));
    assert_eq!([one[0], two[0]], [LEFT + 16.0 + 24.0 + 14.0, LEFT + 16.0]);
    let lines = [TOP + 52.0, TOP + 52.0 + 57.0].map(|y| line_at(&mut app, y));
    let starts = lines.map(|line| line.expect("a line")[0]);
    assert_eq!(starts, [one[0], two[0]]);
}

#[test]
fn a_row_stays_as_something_else_comes_into_its_column() {
    let (is_loading, has_failed) = (signal(false), signal(false));
    let mut app = open(SMALL, move || {
        let bar = || row().height(4.0).accessibility_label("40%");
        let film = column()
            .child(show(move || has_failed.get(), || heading("No network")))
            .child(row_of("One"))
            .child(show(move || is_loading.get(), bar));
        let page = column().padding(LEFT).gap(12.0);
        page.child(film).child(row_of("Two"))
    });
    let rows = |app: &Headless| ["One", "Two"].map(|name| frame(app, name));
    let at = |y: f32| [0.0, y, 320.0, 52.0];
    assert_eq!(rows(&app), [at(0.0), at(52.0)]);
    is_loading.set(true);
    app.settle();
    assert_eq!(rows(&app), [at(0.0), at(52.0 + 4.0 + 12.0)]);
    let inside = 320.0 - 2.0 * LEFT;
    assert_eq!(
        frame(&app, "40%"),
        [LEFT, 52.0, inside, 4.0],
        "off the edges"
    );
    is_loading.set(false);
    has_failed.set(true);
    app.settle();
    let [left, top, _, height] = frame(&app, "No network");
    assert_eq!([left, top], [LEFT; 2], "it is the first one now");
    let below = top + height;
    assert_eq!(rows(&app), [at(below), at(below + 52.0)]);
}

#[test]
fn a_card_of_one_of_some_states_has_its_padding_for_the_others() {
    let is_there = signal(false);
    let mut app = open(SMALL, move || {
        let state = move |is_there| {
            if is_there {
                column().child(row_of("One")).child(row_of("Two"))
            } else {
                heading("Nothing yet")
            }
        };
        let states = card().child(one_of(is_there, state));
        column().padding_top(TOP).child(states)
    });
    assert_eq!(frame(&app, "Nothing yet")[..2], [16.0, TOP + 16.0]);
    is_there.set(true);
    app.settle();
    assert_eq!(frame(&app, "One")[..3], [0.0, TOP, 320.0]);
}

#[test]
fn lines_begin_at_the_words_of_a_card_whose_padding_is_set_last() {
    let mut app = screen(|| {
        card()
            .padding_horizontal(0.0)
            .child(list_row("One"))
            .child(list_row("Two"))
            .padding_horizontal(24.0)
    });
    let words = LEFT + 24.0;
    assert_eq!(frame(&app, "Two")[0], words);
    let line = line_at(&mut app, TOP + 52.0);
    assert_eq!(line, Some([words, LEFT + WIDTH - 1.0]));
}
