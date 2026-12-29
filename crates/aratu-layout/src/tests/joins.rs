//! What covers the padding and the gaps of its column, beside the same tree with margins below zero.

use super::arranged::format_differences;
use super::plans::{FEATURES, Grower, Plan, shrink};
use super::taffy::are_near;
use super::{places, seeds};
use crate::grid::Grid;
use crate::{Axis, Joins, Length, Scrolls, Side, Style, Tree};

fn points(style: &Style, side: Side) -> f32 {
    match style.length(side) {
        Length::Points(points) => points,
        Length::Auto | Length::Fraction(_) => panic!("{side:?} is in points here"),
    }
}

fn add(style: &mut Style, side: Side, by: f32) {
    let now = points(style, side);
    style.set(side, Length::Points(now + by));
}

fn with_margins(plan: &Plan, is_under_a_row: bool) -> Plan {
    let around = plan.style;
    let is_covered = around.direction == Axis::Vertical && !around.reversed && !around.wraps;
    let mut plain = plan.clone();
    let in_flow = |child: &Plan| !child.style.absolute && !child.style.hidden;
    let places: Vec<usize> = (0..plan.children.len())
        .filter(|at| in_flow(&plan.children[*at]))
        .collect();
    let mut under_a_row = vec![false; plan.children.len()];
    for (order, at) in places.iter().enumerate().filter(|_| is_covered) {
        let joins = |at: usize| plan.children[at].joins;
        let before = order.checked_sub(1).map(|before| joins(places[before]));
        let is_under = before.map_or(is_under_a_row, |before| before == Joins::Edges);
        under_a_row[*at] = joins(*at) != Joins::Nothing && is_under;
        let style = &mut plain.children[*at].style;
        let ends_scroll = around.scrolls != Scrolls::Nowhere;
        if joins(*at) == Joins::Edges {
            add(style, Side::MarginLeft, -points(&around, Side::PaddingLeft));
            add(
                style,
                Side::MarginRight,
                -points(&around, Side::PaddingRight),
            );
            if order == 0 && !ends_scroll {
                add(style, Side::MarginTop, -points(&around, Side::PaddingTop));
            }
            if order + 1 == places.len() && !ends_scroll {
                add(
                    style,
                    Side::MarginBottom,
                    -points(&around, Side::PaddingBottom),
                );
            }
        }
        if joins(*at) != Joins::Nothing && before.is_some_and(|before| before != Joins::Nothing) {
            add(style, Side::MarginTop, -points(&around, Side::RowGap));
        }
    }
    for (at, child) in plain.children.iter_mut().enumerate() {
        let is_line = child.style.absolute && child.joins == Joins::Neighbors;
        child.style.hidden |= is_line && !is_under_a_row;
        *child = with_margins(child, under_a_row[at]);
    }
    plain.joins = Joins::Nothing;
    plain
}

fn both(plan: &Plan) -> [Vec<[f32; 4]>; 2] {
    let window = [300.0, 400.0];
    [plan, &with_margins(plan, false)].map(|plan| places(plan, window, Grid::default()))
}

#[test]
fn what_is_covered_is_a_margin_below_zero() {
    let is_in_points = |feature: &&str| !["parts", "spaces in parts", "floats"].contains(feature);
    let features: Vec<_> = FEATURES.into_iter().filter(is_in_points).collect();
    let features = [&features[..], &["joins"]].concat();
    for seed in seeds(20_000) {
        let mut plan = Grower::new(seed, features.clone()).grow(3);
        remove_auto_margins(&mut plan);
        let differs = |plan: &Plan| {
            let [ours, theirs] = both(plan);
            !are_near(&ours, &theirs)
        };
        if differs(&plan) {
            let less = shrink(plan, differs);
            let [ours, theirs] = both(&less);
            panic!("seed {seed}\n{}", format_differences(&less, &ours, &theirs));
        }
    }
}

fn remove_auto_margins(plan: &mut Plan) {
    for side in Side::MARGINS {
        if plan.style.length(side) == Length::Auto {
            plan.style.set(side, Length::Points(3.0));
        }
    }
    plan.children.iter_mut().for_each(remove_auto_margins);
}

#[test]
fn a_box_that_leaves_its_column_has_no_line_under_the_row_above() {
    let [column, above, under, line] = [0, 1, 2, 3];
    let sized = |sides: &[(Side, f32)]| {
        let mut style = Style::new(Axis::Vertical);
        for (side, points) in sides {
            style.set(*side, Length::Points(*points));
        }
        style
    };
    let page = sized(&[(Side::Width, 300.0)]);
    let mut row = sized(&[(Side::Width, 300.0), (Side::Height, 40.0)]);
    let mut thin = sized(&[(Side::Left, 0.0), (Side::Right, 0.0), (Side::Height, 1.0)]);
    thin.absolute = true;
    let mut tree = Tree::new();
    for (node, style) in [page, row, row, thin].into_iter().enumerate() {
        tree.insert(node, style, false);
    }
    for row in [above, under] {
        tree.append(column, row);
        tree.join(row, Joins::Edges);
    }
    tree.append(under, line);
    tree.join(line, Joins::Neighbors);
    let width_of_line = |tree: &mut Tree| {
        tree.compute(column, [300.0, 400.0], 1.0, &mut ());
        tree.rect(line)[2]
    };
    assert_eq!(width_of_line(&mut tree), 300.0);
    row.absolute = true;
    tree.restyle(under, row);
    assert_eq!(width_of_line(&mut tree), 0.0);
}
