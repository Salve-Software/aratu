//! What goes to the edges of a column: rows in a card.

use aratu_layout::{Axis, Joins, Length, Side, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 400.0];
const CARD: usize = 0;

fn column() -> Style {
    Style::new(Axis::Vertical)
}

fn box_of(height: f32) -> Style {
    let mut style = Style::new(Axis::Horizontal);
    style.set(Side::Height, Length::Points(height));
    style
}

fn padded() -> Style {
    let mut style = column();
    style.set_padding([16.0; 4]);
    style.set_gaps([12.0; 2]);
    style
}

fn card() -> Style {
    let mut style = padded();
    style.set(Side::Width, Length::Points(WINDOW[0]));
    style
}

// Lays out a card with these in it, and tells where they are and how tall it is.
fn in_card<const COUNT: usize>(children: [(Style, Joins); COUNT]) -> ([[f32; 4]; COUNT], f32) {
    let mut tree = Tree::new();
    tree.insert(CARD, card(), false);
    for (at, (style, joins)) in children.into_iter().enumerate() {
        tree.insert(at + 1, style, false);
        tree.join(at + 1, joins);
        tree.append(CARD, at + 1);
    }
    tree.compute(CARD, WINDOW, 1.0, &mut ());
    (
        std::array::from_fn(|at| tree.rect(at + 1)),
        tree.rect(CARD)[3],
    )
}

#[test]
fn rows_fill_a_card_with_no_gap_between_them() {
    let row = (box_of(50.0), Joins::Edges);
    let (rows, height) = in_card([row, row]);
    assert_eq!(rows, [[0.0, 0.0, 300.0, 50.0], [0.0, 50.0, 300.0, 50.0]]);
    assert_eq!(height, 100.0);
}

#[test]
fn a_text_among_rows_keeps_the_padding_and_the_gap() {
    let (row, text) = ((box_of(50.0), Joins::Edges), (box_of(20.0), Joins::Nothing));
    let (places, height) = in_card([text, row, text]);
    let expected = [
        [16.0, 16.0, 268.0, 20.0],
        [0.0, 48.0, 300.0, 50.0],
        [16.0, 110.0, 268.0, 20.0],
    ];
    assert_eq!((places, height), (expected, 146.0));
}

#[test]
fn a_line_between_two_rows_keeps_apart_from_nothing_but_the_sides() {
    let (row, line) = (
        (box_of(50.0), Joins::Edges),
        (box_of(1.0), Joins::Neighbors),
    );
    let (places, height) = in_card([row, line, row]);
    assert_eq!(places[1], [16.0, 50.0, 268.0, 1.0]);
    assert_eq!((places[2][1], height), (51.0, 101.0));
}

#[test]
fn the_first_one_that_is_there_covers_the_padding_above() {
    let row = (box_of(50.0), Joins::Edges);
    let mut gone = row;
    gone.0.hidden = true;
    let (places, height) = in_card([gone, row, gone]);
    assert_eq!((places[1], height), ([0.0, 0.0, 300.0, 50.0], 50.0));
}

#[test]
fn a_column_that_keeps_its_padding_has_its_rows_in_it() {
    let mut tree = Tree::new();
    tree.insert(CARD, card(), false);
    tree.keep_padding(CARD);
    tree.insert(1, box_of(50.0), false);
    tree.join(1, Joins::Edges);
    tree.append(CARD, 1);
    for _ in 0..2 {
        tree.compute(CARD, WINDOW, 1.0, &mut ());
        assert_eq!(tree.rect(1), [16.0, 16.0, 268.0, 50.0]);
        tree.restyle(CARD, card());
    }
}

#[test]
fn a_line_is_there_only_between_two_that_touch() {
    let line = {
        let mut style = box_of(1.0);
        style.absolute = true;
        style.set(Side::Left, Length::Points(16.0));
        style.set(Side::Right, Length::Points(0.0));
        style.set(Side::Top, Length::Points(0.0));
        style
    };
    let mut tree = Tree::new();
    tree.insert(CARD, card(), false);
    let [title, first, group, second] = [1, 2, 3, 4];
    for (node, style) in [
        (title, box_of(20.0)),
        (first, box_of(50.0)),
        (group, column()),
        (second, box_of(50.0)),
    ] {
        tree.insert(node, style, false);
        tree.append(if node == second { group } else { CARD }, node);
    }
    let lines = [first + 10, second + 10];
    for row in [first, second] {
        tree.join(row, Joins::Edges);
        tree.insert(row + 10, line, false);
        tree.join(row + 10, Joins::Neighbors);
        tree.append(row, row + 10);
    }
    tree.join_as_children(group);
    let mut seen = move |change: &dyn Fn(&mut Tree)| {
        change(&mut tree);
        tree.compute(CARD, WINDOW, 1.0, &mut ());
        lines.map(|line| tree.rect(line) == [16.0, 0.0, 284.0, 1.0])
    };
    assert_eq!(seen(&|_| ()), [false, true], "the first is under a title");
    let hidden = |is_hidden| {
        move |tree: &mut Tree| {
            let mut style = tree.style(first);
            style.hidden = is_hidden;
            tree.restyle(first, style);
        }
    };
    assert_eq!(seen(&hidden(true)), [false, false]);
    assert_eq!(seen(&hidden(false)), [false, true]);
    let order = [title, group, first];
    assert_eq!(seen(&|tree| tree.set_children(CARD, order)), [true, false]);
}

struct Nested {
    tree: Tree,
}

impl Nested {
    const GROUP: usize = 1;
    const ROW: usize = 2;
    const OTHER: usize = 3;

    fn new() -> Self {
        let mut tree = Tree::new();
        tree.insert(CARD, card(), false);
        tree.insert(Self::GROUP, column(), false);
        tree.insert(Self::ROW, box_of(50.0), false);
        tree.insert(Self::OTHER, box_of(20.0), false);
        tree.join(Self::ROW, Joins::Edges);
        tree.append(Self::GROUP, Self::ROW);
        tree.append(CARD, Self::GROUP);
        Self { tree }
    }

    fn row(&mut self) -> [f32; 4] {
        self.tree.compute(CARD, WINDOW, 1.0, &mut ());
        let ([x, y, ..], [left, top, width, height]) =
            (self.tree.rect(Self::GROUP), self.tree.rect(Self::ROW));
        [x + left, y + top, width, height]
    }
}

#[test]
fn a_column_lies_as_what_it_shows() {
    let mut nested = Nested::new();
    assert!(
        !nested.tree.follow_children(Nested::GROUP),
        "nobody said so"
    );
    assert_eq!(nested.row(), [16.0, 16.0, 268.0, 50.0]);
    nested.tree.join_as_children(Nested::GROUP);
    assert_eq!(nested.row(), [0.0, 0.0, 300.0, 50.0]);
    assert!(!nested.tree.follow_children(Nested::GROUP), "as it was");

    nested.tree.append(Nested::GROUP, Nested::OTHER);
    assert!(nested.tree.follow_children(Nested::GROUP));
    assert_eq!(nested.row(), [0.0, 0.0, 300.0, 50.0], "the row stays");
    let other = nested.tree.rect(Nested::OTHER);
    assert_eq!(other, [16.0, 50.0, 268.0, 20.0], "off the edges");
    assert_eq!(nested.tree.rect(CARD)[3], 86.0);
    nested
        .tree
        .set_children(Nested::GROUP, [Nested::OTHER, Nested::ROW]);
    assert!(nested.tree.follow_children(Nested::GROUP));
    assert_eq!(nested.row(), [0.0, 36.0, 300.0, 50.0]);
    assert_eq!(nested.tree.rect(CARD)[3], 86.0);
    nested.tree.detach(Nested::OTHER);
    assert!(nested.tree.follow_children(Nested::GROUP));
    nested.tree.restyle(Nested::GROUP, padded());
    assert!(
        nested.tree.follow_children(Nested::GROUP),
        "it has a padding"
    );
    assert_eq!(nested.row(), [16.0, 16.0, 268.0, 50.0], "at its edges");
}

#[test]
fn what_is_in_a_column_with_a_row_follows_the_padding_around() {
    let mut nested = Nested::new();
    nested.tree.append(Nested::GROUP, Nested::OTHER);
    nested.tree.join_as_children(Nested::GROUP);
    let mut left_of_other = |change: &dyn Fn(&mut Tree)| {
        change(&mut nested.tree);
        nested.tree.compute(CARD, WINDOW, 1.0, &mut ());
        nested.tree.rect(Nested::OTHER)[0]
    };
    assert_eq!(left_of_other(&|_| ()), 16.0);
    let wide = {
        let mut style = card();
        style.set_padding([24.0; 4]);
        style
    };
    assert_eq!(left_of_other(&|tree| tree.restyle(CARD, wide)), 24.0);
    let said = left_of_other(&|tree| {
        let style = tree.style(Nested::GROUP);
        assert_eq!(style, column(), "what is lent is not said");
        tree.restyle(Nested::GROUP, style);
    });
    assert_eq!(said, 24.0);
    assert_eq!(left_of_other(&|tree| tree.keep_padding(CARD)), 24.0);
    assert_eq!(left_of_other(&|tree| tree.restyle(CARD, wide)), 0.0);
}
