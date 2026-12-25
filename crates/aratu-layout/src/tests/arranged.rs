//! Trees in which some elements lay out their children by rules of their own.

mod alone;
mod changes;
mod line;

use std::rc::Rc;

use super::plans::{FEATURES, Grower, format_plan, shrink};
use super::{LiveTree, Plan, are_near, places, seeds};
use crate::flow::arranged::answers::KEEPS_ANSWERS;
use crate::grid::Grid;
use crate::{Arrange, Length, Side};
use line::Line;

pub(super) fn rules() -> Rc<dyn Arrange> {
    Rc::new(Line)
}

const KNOWN: [&str; 4] = ["align", "rules", "hidden", "grow"];

fn with_flexbox(plan: &Plan) -> Plan {
    let mut plan = plan.clone();
    plan.arranged = false;
    plan.children = plan.children.iter().map(with_flexbox).collect();
    plan
}

fn random_plan(seed: u32, more: &[&'static str]) -> (Grower, Plan) {
    let mut grower = Grower::new(seed, [&KNOWN, more].concat());
    let mut plan = grower.grow(3);
    plan.style.set(Side::Width, Length::Points(300.0));
    plan.style.set(Side::Height, Length::Points(400.0));
    (grower, plan)
}

#[test]
fn rows_and_columns_by_rules_are_as_by_flexbox() {
    let window = [300.0, 400.0];
    let grid = Grid::new(1024.0);
    let is_wrong = |plan: &Plan| {
        !are_near(
            &places(plan, window, grid),
            &places(&with_flexbox(plan), window, grid),
        )
    };
    for seed in seeds(20_000) {
        let (_, plan) = random_plan(seed, &[]);
        if is_wrong(&plan) {
            let less = shrink(plan, is_wrong);
            let (rules, flexbox) = (
                places(&less, window, grid),
                places(&with_flexbox(&less), window, grid),
            );
            let plan = format_plan(&less, 0);
            panic!("seed {seed}\n{plan}rules {rules:?}\nflexbox {flexbox:?}");
        }
    }
}

fn places_with_no_answers_kept(plan: &Plan, window: [f32; 2], grid: Grid) -> Vec<[f32; 4]> {
    KEEPS_ANSWERS.set(false);
    let places = places(plan, window, grid);
    KEEPS_ANSWERS.set(true);
    places
}

// The places after each box are the ones after the changes and the ones of a new tree.
fn format_differences(plan: &Plan, changed: &[[f32; 4]], fresh: &[[f32; 4]]) -> String {
    let boxes = format_plan(plan, 0);
    let places = changed.iter().zip(fresh);
    let lines = boxes.lines().zip(places).map(|(line, (changed, fresh))| {
        let mark = if are_near(&[*changed], &[*fresh]) {
            ""
        } else {
            "<-- "
        };
        format!("{line}\n{mark}{changed:?} {fresh:?}\n")
    });
    lines.collect()
}

fn change_and_compare(seed: u32, mut grower: Grower, mut plan: Plan) {
    let mut live = LiveTree::default();
    live.plant(&mut plan);
    let (mut window, mut scale) = ([300.0, 400.0], 1.0);
    for step in 0..12 {
        let grid = Grid::new(scale);
        let changed = live.places(&plan, window, grid);
        let fresh = places_with_no_answers_kept(&plan, window, grid);
        assert!(
            are_near(&changed, &fresh),
            "seed {seed}, step {step}\n{}",
            format_differences(&plan, &changed, &fresh)
        );
        for _ in 0..grower.random.below(4) {
            grower.change(&mut plan, &mut live);
        }
        if grower.random.one_in(6) {
            window = [0; 2].map(|_| grower.random.between(100, 500));
        }
        if grower.random.one_in(6) {
            scale = grower.random.pick(&[1.0, 2.0, 2.625, 3.5]);
        }
    }
}

#[test]
fn what_changes_among_rules_is_laid_out_as_a_new_tree() {
    for seed in seeds(8_000) {
        let (grower, plan) = random_plan(seed, &["parts", "apart"]);
        change_and_compare(seed, grower, plan);
    }
}

#[test]
fn rules_go_with_everything_that_flexbox_has() {
    for seed in seeds(8_000) {
        let (grower, plan) = random_plan(seed, &FEATURES);
        change_and_compare(seed, grower, plan);
    }
}

#[test]
fn a_copy_lays_out_its_children_by_the_same_rules() {
    let (window, grid) = ([300.0, 400.0], Grid::new(1.0));
    for seed in seeds(2_000) {
        let (_, mut plan) = random_plan(seed, &["parts"]);
        let mut live = LiveTree::default();
        live.plant(&mut plan);
        let order = live.tree.in_order(plan.node);
        let cutting = live.tree.cut(&order);
        let at = live.words.of.len();
        live.tree.plant(&cutting, at);
        let words = order.iter().map(|node| live.words.of[*node].clone());
        let words: Vec<Vec<f32>> = words.collect();
        live.words.of.extend(words);
        let first = live.places(&plan, window, grid);
        (live.tree).compute_on(grid, at, window, &mut live.words);
        let copies = (at..at + order.len()).map(|node| live.tree.rect(node));
        let copy: Vec<[f32; 4]> = copies.collect();
        assert_eq!(copy, first, "seed {seed}\n{}", format_plan(&plan, 0));
        let copies: Vec<usize> = (at..at + order.len()).collect();
        let [of_first, of_copy] = [&order, &copies].map(|nodes| live.tree.rules.insides(nodes));
        assert_eq!(of_copy, of_first, "seed {seed}");
    }
}
