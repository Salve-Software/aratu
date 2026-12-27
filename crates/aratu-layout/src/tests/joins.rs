//! What covers the padding and the gaps of its column, beside the same tree with margins below zero.

use super::arranged::format_differences;
use super::plans::{FEATURES, Grower, Plan, shrink};
use super::taffy::are_near;
use super::{places, seeds};
use crate::grid::Grid;
use crate::{Axis, Joins, Length, Scrolls, Side, Style};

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

fn with_margins(plan: &Plan) -> Plan {
    let around = plan.style;
    let is_covered = around.direction == Axis::Vertical && !around.reversed && !around.wraps;
    let mut plain = plan.clone();
    plain.children = plan.children.iter().map(with_margins).collect();
    let in_flow = |child: &Plan| !child.style.absolute && !child.style.hidden;
    let places: Vec<usize> = (0..plan.children.len())
        .filter(|at| in_flow(&plan.children[*at]))
        .collect();
    for (order, at) in places.iter().enumerate().filter(|_| is_covered) {
        let joins = |at: usize| plan.children[at].joins;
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
        let before = order.checked_sub(1).map(|before| joins(places[before]));
        if joins(*at) != Joins::Nothing && before.is_some_and(|before| before != Joins::Nothing) {
            add(style, Side::MarginTop, -points(&around, Side::RowGap));
        }
    }
    plain.joins = Joins::Nothing;
    plain
}

fn both(plan: &Plan) -> [Vec<[f32; 4]>; 2] {
    let window = [300.0, 400.0];
    [plan, &with_margins(plan)].map(|plan| places(plan, window, Grid::default()))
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
