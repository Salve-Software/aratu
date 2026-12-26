//! Paddings and gaps as fractions of what they are in.

use std::rc::Rc;

use aratu_layout::{
    Align, Arrange, AvailableWidth, Axis, Children, Length, Measure, Room, Side, Size, Style, Tree,
};

const WINDOW: [f32; 2] = [200.0, 400.0];

struct Words;

impl Measure for Words {
    fn width(&mut self, _: usize, room: AvailableWidth) -> f32 {
        match room {
            AvailableWidth::MinContent => 20.0,
            AvailableWidth::MaxContent => 60.0,
            AvailableWidth::Definite(width) => width.clamp(20.0, 60.0),
        }
    }

    fn height(&mut self, _: usize, width: f32) -> f32 {
        if width < 60.0 { 30.0 } else { 10.0 }
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        8.0
    }
}

// Puts what is in it one under the other, and never says what its paddings are of.
struct Pile;

impl Arrange for Pile {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let width = room.signed()[0].abs();
        let heights = (children.all().into_iter())
            .map(|child| children.size(child, Room::of_width(width)).height);
        Size::new(width, heights.sum())
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let mut top = 0.0;
        for child in children.all() {
            let height = children.size(child, Room::of_width(size.width)).height;
            children.place(child, [0.0, top, size.width, height]);
            top += height;
        }
    }
}

fn pile() -> Rc<dyn Arrange> {
    Rc::new(Pile)
}

fn styled(direction: Axis, lengths: &[(Side, Length)]) -> Style {
    let mut style = Style::new(direction);
    for (side, length) in lengths {
        style.set(*side, *length);
    }
    style
}

fn column(lengths: &[(Side, Length)]) -> Style {
    styled(Axis::Vertical, lengths)
}

fn row(lengths: &[(Side, Length)]) -> Style {
    styled(Axis::Horizontal, lengths)
}

fn screen(style: Style) -> Tree {
    let mut tree = Tree::new();
    let mut style = style;
    style.set(Side::Width, Length::Fraction(1.0));
    style.set(Side::Height, Length::Fraction(1.0));
    tree.insert(0, style, false);
    tree
}

fn add(tree: &mut Tree, parent: usize, node: usize, style: Style, is_text: bool) {
    tree.insert(node, style, is_text);
    tree.append(parent, node);
}

fn lay_out(tree: &mut Tree, window: [f32; 2]) {
    tree.compute(0, window, 1.0, &mut Words);
}

fn all_around(part: f32) -> [(Side, Length); 4] {
    Side::PADDINGS.map(|side| (side, Length::Fraction(part)))
}

#[test]
fn a_padding_in_fractions_is_of_the_width_around_on_all_sides() {
    let mut tree = screen(column(&[(Side::PaddingLeft, Length::Points(40.0))]));
    add(&mut tree, 0, 1, column(&all_around(0.1)), true);
    lay_out(&mut tree, WINDOW);
    assert_eq!(tree.padding(1), [16.0; 4]);
    assert_eq!(tree.rect(1), [40.0, 0.0, 160.0, 10.0 + 32.0]);
    assert_eq!(tree.content_rect(1), [16.0, 16.0, 128.0, 10.0]);
}

#[test]
fn a_box_around_that_gets_wider_or_narrower_pads_what_did_not_change() {
    let mut tree = screen(column(&[]));
    add(&mut tree, 0, 1, column(&all_around(0.1)), false);
    add(&mut tree, 1, 2, column(&[]), true);
    for (width, padding, height) in [(200.0, 20.0, 10.0), (60.0, 6.0, 30.0), (200.0, 20.0, 10.0)] {
        lay_out(&mut tree, [width, 400.0]);
        assert_eq!(tree.rect(1), [0.0, 0.0, width, height + 2.0 * padding]);
        assert_eq!(tree.rect(2)[..2], [padding; 2], "in {width}");
    }
}

#[test]
fn a_box_as_wide_as_its_content_counts_no_padding_that_is_a_fraction_of_it() {
    let mut start = column(&[]);
    start.align = Align::Start;
    let mut tree = screen(start);
    add(&mut tree, 0, 1, column(&[]), false);
    let sides = [Side::PaddingLeft, Side::PaddingRight].map(|side| (side, Length::Fraction(0.25)));
    add(&mut tree, 1, 2, column(&sides), true);
    lay_out(&mut tree, WINDOW);
    assert_eq!(tree.rect(1), [0.0, 0.0, 60.0, 30.0]);
    assert_eq!(
        (tree.padding(2), tree.rect(2)[2]),
        ([15.0, 0.0, 15.0, 0.0], 60.0)
    );
}

#[test]
fn a_gap_in_fractions_is_of_the_room_in_the_box_itself() {
    let gaps = [
        (Side::ColumnGap, Length::Fraction(0.1)),
        (Side::RowGap, Length::Fraction(0.1)),
        (Side::PaddingLeft, Length::Points(50.0)),
    ];
    let small = row(&[
        (Side::Width, Length::Points(20.0)),
        (Side::Height, Length::Points(20.0)),
    ]);
    for (direction, second) in [
        (Axis::Horizontal, [50.0 + 20.0 + 15.0, 0.0]),
        (Axis::Vertical, [50.0, 20.0 + 40.0]),
    ] {
        let mut tree = screen(styled(direction, &gaps));
        add(&mut tree, 0, 1, small, false);
        add(&mut tree, 0, 2, small, false);
        lay_out(&mut tree, WINDOW);
        assert_eq!(tree.rect(2)[..2], second, "{direction:?}");
    }
}

#[test]
fn a_gap_that_is_a_fraction_of_the_height_of_the_content_is_none() {
    let mut start = row(&[]);
    start.align = Align::Start;
    let mut tree = screen(start);
    let gap = (Side::RowGap, Length::Fraction(0.5));
    add(&mut tree, 0, 1, column(&[gap]), false);
    add(&mut tree, 1, 2, column(&[]), true);
    add(&mut tree, 1, 3, column(&[]), true);
    lay_out(&mut tree, WINDOW);
    assert_eq!((tree.rect(1)[3], tree.rect(3)[1]), (20.0, 10.0));

    let given = (Side::Height, Length::Points(20.0));
    tree.restyle(1, column(&[gap, given]));
    lay_out(&mut tree, WINDOW);
    assert_eq!((tree.rect(1)[3], tree.rect(3)[1]), (20.0, 20.0));
}

#[test]
fn a_box_that_moves_into_rules_that_never_pad_it_loses_the_padding_it_had() {
    let mut tree = screen(column(&[]));
    add(&mut tree, 0, 1, column(&[]), false);
    add(&mut tree, 0, 2, column(&[]), false);
    tree.arrange(2, Some(pile()));
    add(&mut tree, 1, 3, column(&all_around(0.1)), true);
    for (around, padding) in [(1, 20.0), (2, 0.0), (1, 20.0)] {
        tree.detach(3);
        tree.append(around, 3);
        lay_out(&mut tree, WINDOW);
        assert_eq!(tree.padding(3), [padding; 4], "in {around}");
        assert_eq!(tree.rect(3), [0.0, 0.0, 200.0, 10.0 + 2.0 * padding]);
        assert_eq!(tree.rect(around)[3], 10.0 + 2.0 * padding);
    }
}

#[test]
fn a_box_loses_its_padding_where_the_one_around_it_gets_rules_that_never_pad_it() {
    let mut tree = screen(column(&[]));
    add(&mut tree, 0, 1, column(&[]), false);
    add(&mut tree, 1, 2, column(&all_around(0.1)), true);
    for (rules, padding) in [(None, 20.0), (Some(pile()), 0.0), (None, 20.0)] {
        tree.arrange(1, rules);
        lay_out(&mut tree, WINDOW);
        assert_eq!(tree.padding(2), [padding; 4]);
        assert_eq!(tree.rect(1), [0.0, 0.0, 200.0, 10.0 + 2.0 * padding]);
    }
}

#[test]
fn a_box_keeps_its_padding_when_another_one_gets_rules() {
    let mut tree = screen(column(&[]));
    add(&mut tree, 0, 1, column(&all_around(0.1)), true);
    add(&mut tree, 0, 2, column(&[]), false);
    lay_out(&mut tree, WINDOW);
    tree.arrange(2, Some(pile()));
    lay_out(&mut tree, WINDOW);
    assert_eq!(tree.padding(1), [20.0; 4]);
    assert_eq!(tree.rect(1), [0.0, 0.0, 200.0, 50.0]);
}

#[test]
fn a_box_that_covers_one_with_rules_is_padded_by_its_width() {
    let mut tree = screen(column(&[]));
    tree.arrange(0, Some(pile()));
    let mut style = column(&all_around(0.1));
    style.absolute = true;
    add(&mut tree, 0, 1, style, false);
    add(&mut tree, 1, 2, column(&[]), true);
    tree.cover(1);
    lay_out(&mut tree, WINDOW);
    assert_eq!(tree.rect(1), [0.0, 0.0, 200.0, 400.0]);
    assert_eq!(tree.rect(2), [20.0, 20.0, 160.0, 10.0]);
}
