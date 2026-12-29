//! A box as tall as its content has its children placed by the measure of it.

use super::{LiveTree, Words};
use crate::flow::lines::ITEMS;
use crate::{Align, Axis, Length, Scrolls, Side, Style};

fn sized(direction: Axis, sides: &[(Side, f32)]) -> Style {
    let mut style = Style::new(direction);
    for (side, points) in sides {
        style.set(*side, Length::Points(*points));
    }
    style
}

fn tree_of(parts: &[(Option<usize>, Style, &[f32])]) -> LiveTree {
    let mut live = LiveTree {
        words: Words {
            of: parts.iter().map(|(_, _, words)| words.to_vec()).collect(),
            ..Words::default()
        },
        ..LiveTree::default()
    };
    for (node, (parent, style, words)) in parts.iter().enumerate() {
        live.tree.insert(node, *style, !words.is_empty());
        if let Some(parent) = parent {
            live.tree.append(*parent, node);
        }
    }
    live
}

fn compute(live: &mut LiveTree) {
    live.tree.compute(0, [300.0, 400.0], 1.0, &mut live.words);
}

#[test]
fn a_list_of_cards_makes_each_item_once() {
    let page = sized(Axis::Vertical, &[(Side::Width, 300.0)]);
    let mut card = sized(Axis::Horizontal, &[]);
    card.align = Align::Center;
    card.set_padding([8.0; 4]);
    let texts = sized(Axis::Vertical, &[(Side::Width, 100.0)]);
    let text = sized(Axis::Vertical, &[]);
    let mut parts: Vec<(Option<usize>, Style, &[f32])> = vec![(None, page, &[])];
    for _ in 0..50 {
        let at = parts.len();
        parts.extend([
            (Some(0), card, &[][..]),
            (Some(at), sized(Axis::Vertical, &[(Side::Width, 40.0)]), &[]),
            (Some(at), texts, &[]),
            (Some(at + 2), text, &[20.0, 30.0]),
            (Some(at + 2), text, &[10.0]),
        ]);
    }
    let mut live = tree_of(&parts);
    ITEMS.set(0);
    compute(&mut live);
    let cards = 50;
    assert!(ITEMS.get() < parts.len() + cards, "{}", ITEMS.get());

    ITEMS.set(0);
    live.words.of[4] = vec![90.0, 90.0, 90.0, 90.0];
    live.tree.mark_dirty(4);
    compute(&mut live);
    assert_eq!(live.tree.rect(1), [0.0, 0.0, 300.0, 50.0 + 16.0]);
    assert!(ITEMS.get() <= cards + 10, "{}", ITEMS.get());
}

// As `.flex(1.0)` of the elements says it.
fn taking_what_is_left() -> Style {
    let mut style = sized(
        Axis::Vertical,
        &[(Side::Basis, 0.0), (Side::MinHeight, 0.0)],
    );
    (style.grow, style.shrink) = (1.0, 1.0.into());
    style
}

#[test]
fn a_page_that_takes_what_is_left_makes_each_item_once() {
    let window = sized(
        Axis::Vertical,
        &[(Side::Width, 300.0), (Side::Height, 400.0)],
    );
    let bar = sized(Axis::Horizontal, &[(Side::Height, 40.0)]);
    let mut page = taking_what_is_left();
    page.scrolls = Scrolls::Vertically;
    let row = sized(Axis::Horizontal, &[(Side::Height, 30.0)]);
    let mut parts: Vec<(Option<usize>, Style, &[f32])> = vec![
        (None, window, &[]),
        (Some(0), bar, &[]),
        (Some(0), page, &[]),
    ];
    parts.extend([(Some(2), row, &[][..]); 100]);
    let mut live = tree_of(&parts);
    ITEMS.set(0);
    compute(&mut live);
    assert_eq!(live.tree.rect(2), [0.0, 40.0, 300.0, 360.0]);
    assert_eq!(ITEMS.get(), parts.len() - 1);
}

#[test]
fn a_height_in_parts_that_comes_later_is_of_the_height_given_from_above() {
    let window = sized(
        Axis::Vertical,
        &[(Side::Width, 300.0), (Side::Height, 400.0)],
    );
    let (column, row) = (sized(Axis::Vertical, &[]), sized(Axis::Horizontal, &[]));
    let small = sized(Axis::Vertical, &[(Side::Width, 9.0), (Side::Height, 10.0)]);
    let tall = sized(Axis::Vertical, &[(Side::Width, 9.0), (Side::Height, 83.0)]);
    let mut live = tree_of(&[
        (None, window, &[]),
        (Some(0), column, &[]),
        (Some(1), row, &[]),
        (Some(2), small, &[]),
        (Some(2), tall, &[]),
    ]);
    compute(&mut live);
    assert_eq!(live.tree.rect(3)[3], 10.0);
    let mut whole = small;
    whole.set(Side::Height, Length::Fraction(1.0));
    live.tree.restyle(3, whole);
    compute(&mut live);
    assert_eq!(live.tree.rect(3)[3], 83.0);
}

#[test]
fn a_box_as_wide_as_it_is_tall_shrinks_by_the_height_that_it_is_stretched_to() {
    let mut group = sized(Axis::Horizontal, &[]);
    group.shrink = 1.0.into();
    let mut half_as_wide = sized(Axis::Horizontal, &[]);
    half_as_wide.set(Side::Height, Length::Fraction(1.0));
    half_as_wide.ratio = 0.5;
    let mut live = tree_of(&[
        (None, sized(Axis::Horizontal, &[(Side::Width, 85.0)]), &[]),
        (Some(0), group, &[]),
        (
            Some(1),
            sized(
                Axis::Vertical,
                &[(Side::Width, 97.0), (Side::Height, 132.0)],
            ),
            &[],
        ),
        (Some(1), half_as_wide, &[200.0, 191.0]),
    ]);
    compute(&mut live);
    assert_eq!(live.tree.rect(1)[2], 97.0 + 66.0);
}

#[test]
fn rows_by_their_baselines_in_one_another_make_each_item_a_few_times() {
    let text = sized(Axis::Vertical, &[]);
    for scrolls in [Scrolls::Nowhere, Scrolls::BothWays] {
        let mut row = sized(Axis::Horizontal, &[]);
        (row.align, row.scrolls) = (Align::Baseline, scrolls);
        let mut parts: Vec<(Option<usize>, Style, &[f32])> = vec![(None, row, &[])];
        let mut inner = 0;
        for _ in 0..12 {
            parts.extend([(Some(inner), row, &[][..]), (Some(inner), text, &[10.0])]);
            inner = parts.len() - 2;
        }
        parts.push((Some(inner), text, &[20.0]));
        let mut live = tree_of(&parts);
        for words in [vec![20.0], vec![30.0]] {
            let last = parts.len() - 1;
            live.words.of[last] = words;
            live.tree.mark_dirty(last);
            ITEMS.set(0);
            compute(&mut live);
            assert!(ITEMS.get() <= 3 * parts.len(), "{}", ITEMS.get());
        }
    }
}

#[test]
fn boxes_in_one_another_that_are_too_tall_make_each_item_a_few_times() {
    let sides = [(Side::Width, 300.0), (Side::Height, 400.0)];
    let bar = sized(Axis::Horizontal, &[(Side::Height, 2.0)]);
    let column = sized(Axis::Vertical, &[]);
    let mut rows = column;
    rows.scrolls = Scrolls::Vertically;
    let mut parts: Vec<(Option<usize>, Style, &[f32])> =
        vec![(None, sized(Axis::Vertical, &sides), &[])];
    let mut inner = 0;
    for _ in 0..40 {
        parts.extend([(Some(inner), bar, &[][..]), (Some(inner), column, &[])]);
        inner = parts.len() - 1;
    }
    let list = parts.len();
    let row = sized(Axis::Horizontal, &[(Side::Height, 500.0)]);
    parts.extend([(Some(inner), rows, &[][..]), (Some(list), row, &[])]);
    let mut live = tree_of(&parts);
    for height in [500.0, 600.0] {
        let row = sized(Axis::Horizontal, &[(Side::Height, height)]);
        live.tree.restyle(list + 1, row);
        ITEMS.set(0);
        compute(&mut live);
        assert_eq!(live.tree.rect(list)[3], 400.0 - 40.0 * 2.0);
        assert!(ITEMS.get() <= 3 * parts.len(), "{}", ITEMS.get());
    }
}

#[test]
fn boxes_in_one_another_that_change_at_once_make_each_item_a_few_times() {
    let depth = 40;
    let boxed = |padding: f32| {
        let mut style = sized(Axis::Vertical, &[]);
        style.set_padding([padding; 4]);
        style
    };
    let (page, text) = (
        sized(Axis::Vertical, &[(Side::Width, 300.0)]),
        sized(Axis::Vertical, &[]),
    );
    let mut parts: Vec<(Option<usize>, Style, &[f32])> = vec![(None, page, &[])];
    let mut boxes = Vec::new();
    for _ in 0..depth {
        boxes.push(parts.len());
        parts.push((
            boxes.iter().rev().nth(1).copied().or(Some(0)),
            boxed(2.0),
            &[],
        ));
        parts.push((boxes.last().copied(), text, &[20.0, 30.0]));
    }
    let mut live = tree_of(&parts);
    compute(&mut live);
    for padding in [3.0, 2.0] {
        for node in &boxes {
            live.tree.restyle(*node, boxed(padding));
        }
        boxes.reverse();
        ITEMS.set(0);
        compute(&mut live);
        assert!(ITEMS.get() <= 2 * parts.len(), "{}", ITEMS.get());
        let innermost = live.tree.rect(2 * depth);
        assert_eq!(innermost[2], 300.0 - 2.0 * padding * depth as f32);
    }
}
