//! Columns and rows that scroll both ways.

use crate::{Axis, Length, Scrolls, Side, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 300.0];

fn sized(direction: Axis, [width, height]: [f32; 2]) -> Style {
    let mut style = Style::new(direction);
    style.set(Side::Width, Length::Points(width));
    style.set(Side::Height, Length::Points(height));
    style
}

#[test]
fn a_column_is_as_wide_inside_as_the_widest_of_its_children() {
    let mut tree = Tree::new();
    let [root, column, cells, line, half, one, other] = [0, 1, 2, 3, 4, 5, 6];
    let mut both = sized(Axis::Vertical, [100.0, 50.0]);
    both.scrolls = Scrolls::BothWays;
    both.set_padding([10.0, 0.0, 5.0, 0.0]);
    let mut part = sized(Axis::Vertical, [0.0, 30.0]);
    part.set(Side::Width, Length::Fraction(0.5));
    let cell = sized(Axis::Vertical, [80.0, 20.0]);
    let mut thin = Style::new(Axis::Vertical);
    thin.set(Side::Height, Length::Points(5.0));
    let rows = Style::new(Axis::Horizontal);
    let root_style = sized(Axis::Vertical, [300.0, 300.0]);
    let all = [
        (root, root_style),
        (column, both),
        (cells, rows),
        (line, thin),
        (half, part),
        (one, cell),
        (other, cell),
    ];
    for (node, style) in all {
        tree.insert(node, style, false);
    }
    tree.append(root, column);
    for child in [cells, line, half] {
        tree.append(column, child);
    }
    for child in [one, other] {
        tree.append(cells, child);
    }
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(column), [0.0, 0.0, 100.0, 50.0]);
    assert_eq!(tree.rect(cells), [10.0, 0.0, 160.0, 20.0]);
    assert_eq!(tree.rect(line), [10.0, 20.0, 160.0, 5.0]);
    assert_eq!(tree.rect(half), [10.0, 25.0, 80.0, 30.0]);

    tree.restyle(other, sized(Axis::Vertical, [20.0, 20.0]));
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(line), [10.0, 20.0, 100.0, 5.0], "it follows them");
    tree.restyle(one, sized(Axis::Vertical, [20.0, 20.0]));
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(line), [10.0, 20.0, 85.0, 5.0], "down to its own");
}

#[test]
fn what_scrolls_both_ways_gives_way_to_what_is_beside_it() {
    let mut tree = Tree::new();
    let [row, both, wide, beside] = [0, 1, 2, 3];
    let mut column = Style::new(Axis::Vertical);
    (column.scrolls, column.shrink) = (Scrolls::BothWays, 1.0.into());
    column.set(Side::Basis, Length::Points(0.0));
    column.grow = 1.0;
    tree.insert(row, sized(Axis::Horizontal, [200.0, 100.0]), false);
    tree.insert(both, column, false);
    tree.insert(wide, sized(Axis::Vertical, [500.0, 400.0]), false);
    tree.insert(beside, sized(Axis::Vertical, [50.0, 10.0]), false);
    tree.append(row, both);
    tree.append(both, wide);
    tree.append(row, beside);
    tree.compute(row, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(both), [0.0, 0.0, 150.0, 100.0]);
    assert_eq!(tree.rect(wide), [0.0, 0.0, 500.0, 400.0]);
    assert_eq!(tree.end(wide), [500.0, 400.0]);
}

#[test]
fn a_row_is_as_tall_inside_as_the_tallest_of_its_children() {
    let mut tree = Tree::new();
    let [root, row, cells, line, half, one, other] = [0, 1, 2, 3, 4, 5, 6];
    let mut both = sized(Axis::Horizontal, [50.0, 100.0]);
    both.scrolls = Scrolls::BothWays;
    both.set_padding([0.0, 10.0, 0.0, 5.0]);
    let mut part = sized(Axis::Vertical, [30.0, 0.0]);
    part.set(Side::Height, Length::Fraction(0.5));
    let cell = sized(Axis::Vertical, [20.0, 80.0]);
    let mut thin = Style::new(Axis::Vertical);
    thin.set(Side::Width, Length::Points(5.0));
    let all = [
        (root, sized(Axis::Vertical, [300.0, 300.0])),
        (row, both),
        (cells, Style::new(Axis::Vertical)),
        (line, thin),
        (half, part),
        (one, cell),
        (other, cell),
    ];
    for (node, style) in all {
        tree.insert(node, style, false);
    }
    tree.append(root, row);
    for child in [cells, line, half] {
        tree.append(row, child);
    }
    for child in [one, other] {
        tree.append(cells, child);
    }
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(row), [0.0, 0.0, 50.0, 100.0]);
    assert_eq!(tree.rect(cells), [0.0, 10.0, 20.0, 160.0]);
    assert_eq!(tree.rect(line), [20.0, 10.0, 5.0, 160.0]);
    assert_eq!(tree.rect(half), [25.0, 10.0, 30.0, 80.0]);

    tree.restyle(other, sized(Axis::Vertical, [20.0, 20.0]));
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(line), [20.0, 10.0, 5.0, 100.0], "it follows them");
    tree.restyle(one, sized(Axis::Vertical, [20.0, 20.0]));
    tree.compute(root, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(line), [20.0, 10.0, 5.0, 85.0], "down to its own");
}

#[test]
fn a_row_that_scrolls_both_ways_gives_way_to_what_is_under_it() {
    let mut tree = Tree::new();
    let [column, both, tall, under] = [0, 1, 2, 3];
    let mut row = Style::new(Axis::Horizontal);
    (row.scrolls, row.shrink) = (Scrolls::BothWays, 1.0.into());
    row.set(Side::Basis, Length::Points(0.0));
    row.grow = 1.0;
    tree.insert(column, sized(Axis::Vertical, [100.0, 200.0]), false);
    tree.insert(both, row, false);
    tree.insert(tall, sized(Axis::Vertical, [400.0, 500.0]), false);
    tree.insert(under, sized(Axis::Vertical, [10.0, 50.0]), false);
    tree.append(column, both);
    tree.append(both, tall);
    tree.append(column, under);
    tree.compute(column, WINDOW, 1.0, &mut ());
    assert_eq!(tree.rect(both), [0.0, 0.0, 100.0, 150.0]);
    assert_eq!(tree.rect(tall), [0.0, 0.0, 400.0, 500.0]);
    assert_eq!(tree.end(tall), [400.0, 500.0]);
}
