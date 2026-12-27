//! Whoever looks only at what changed, and at what the layout tells, sees each box where it is.

use std::collections::{HashMap, HashSet};

use super::arranged::line::Line;
use super::plans::{FEATURES, Grower, NOT_IN_TAFFY, Plan, format_plan, nodes};
use super::{LiveTree, are_near, format_differences, places, seeds};
use crate::grid::Grid;
use crate::{Axis, Length, Side, Style, Tree};

#[derive(PartialEq)]
struct Said {
    style: Style,
    words: Vec<f32>,
    rules: Option<Line>,
    children: Vec<usize>,
    around: Option<usize>,
}

fn all_said(plan: &Plan, around: Option<usize>, all: &mut HashMap<usize, Said>) {
    let said = Said {
        style: plan.style,
        words: plan.words.clone(),
        rules: plan.rules,
        children: plan.children.iter().map(|child| child.node).collect(),
        around,
    };
    all.insert(plan.node, said);
    for child in &plan.children {
        all_said(child, Some(plan.node), all);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    corner: [f32; 2],
    size: [f32; 2],
    content: Option<[f32; 4]>,
}

#[derive(Default)]
struct Watcher {
    said: HashMap<usize, Said>,
    seen: HashMap<usize, Seen>,
    kept: usize,
}

impl Watcher {
    // With all that is around it.
    fn changed(&mut self, plan: &Plan, touched: &[usize]) -> HashSet<usize> {
        let mut said = HashMap::new();
        all_said(plan, None, &mut said);
        let mut changed = HashSet::new();
        for (node, now) in &said {
            let has_changed = touched.contains(node) || self.said.get(node) != Some(now);
            let mut above = has_changed.then_some(*node);
            while let Some(node) = above.filter(|node| changed.insert(*node)) {
                above = said[&node].around;
            }
        }
        self.said = said;
        changed
    }

    fn look(&mut self, tree: &mut Tree, root: usize, changed: &HashSet<usize>, is_told: bool) {
        let mut pending = vec![(root, [0.0; 2], false)];
        while let Some((node, [left, top], is_reached)) = pending.pop() {
            let [x, y, width, height] = tree.rect(node);
            let (corner, size) = ([left + x, top + y], [width, height]);
            let before = self.seen.get(&node);
            let has_moved = before.is_none_or(|seen| (seen.corner, seen.size) != (corner, size));
            let is_rearranged = is_told && tree.take_rearranged(node);
            if !(is_reached || has_moved || is_rearranged || changed.contains(&node)) {
                continue;
            }
            let is_empty = size == [0.0; 2];
            let content = (!is_empty).then(|| tree.content_rect(node));
            let seen = Seen {
                corner,
                size,
                content,
            };
            let keeps_what_is_inside = before.is_some_and(|before| {
                let is_as_wide = (before.corner, before.size[0]) == (corner, width);
                is_as_wide && has_moved && !(is_rearranged || changed.contains(&node))
            });
            self.seen.insert(node, seen);
            if keeps_what_is_inside && tree.is_the_same_at_any_height(node) {
                self.kept += 1;
                continue;
            }
            pending.extend(tree.children(node).map(|child| (child, corner, has_moved)));
        }
    }

    fn follow(&mut self, live: &mut LiveTree, plan: &Plan, window: [f32; 2], scale: f32) {
        let changed = self.changed(plan, &std::mem::take(&mut live.touched));
        let is_told = (live.tree).compute(plan.node, window, scale, &mut live.words);
        self.look(&mut live.tree, plan.node, &changed, is_told);
    }

    fn expect_all_as_they_are(&self, live: &mut LiveTree, plan: &Plan, when: &str) {
        let mut anew = Self::default();
        anew.look(&mut live.tree, plan.node, &HashSet::new(), false);
        let mut all = Vec::new();
        nodes(plan, &mut all);
        for node in all {
            if !is_shown(&live.tree, node) {
                let size = self.seen.get(&node).map(|seen| seen.size);
                let is_gone = size.is_none_or(|size| size == [0.0; 2]);
                assert!(is_gone, "{when}, {node} is hidden");
                continue;
            }
            assert_eq!(
                self.seen.get(&node),
                anew.seen.get(&node),
                "{when}, {node} in\n{}",
                format_plan(plan, 0)
            );
        }
    }
}

fn is_shown(tree: &Tree, node: usize) -> bool {
    std::iter::successors(Some(node), |node| tree.parent(*node))
        .all(|node| !tree.styles.common(node).hidden)
}

#[test]
fn what_moves_in_a_box_that_did_not_change_is_told() {
    for seed in seeds(4_000) {
        let features = [&FEATURES[..], &NOT_IN_TAFFY, &["rules", "grow"]].concat();
        let mut grower = Grower::new(seed, features);
        let (mut plan, mut live) = (grower.grow(3), LiveTree::default());
        live.plant(&mut plan);
        let mut watcher = Watcher::default();
        let mut window = [300.0, 400.0];
        for step in 0..12 {
            watcher.follow(&mut live, &plan, window, 2.0);
            let when = format!("seed {seed}, step {step}");
            watcher.expect_all_as_they_are(&mut live, &plan, &when);
            for _ in 0..grower.random.below(4) {
                grower.change(&mut plan, &mut live);
            }
            if grower.random.one_in(6) {
                window = [0; 2].map(|_| grower.random.between(100, 500));
            }
        }
    }
}

fn as_large_as_the_window(axis: Axis) -> Style {
    let mut style = Style::new(axis);
    for side in [Side::Width, Side::Height] {
        style.set(side, Length::Fraction(1.0));
    }
    style
}

#[test]
fn what_stays_in_a_box_that_gets_taller_or_lower_is_where_it_was() {
    let (mut kept, seeds) = (0, seeds(4_000));
    let count = seeds.len();
    for seed in seeds {
        let mut features = [&FEATURES[..], &NOT_IN_TAFFY, &["rules", "grow"]].concat();
        features.retain(|feature| !["justify", "flex"].contains(feature));
        let mut grower = Grower::new(seed, features);
        let (mut plan, mut live) = (grower.grow(3), LiveTree::default());
        let axis = grower.random.pick(&[Axis::Horizontal, Axis::Vertical]);
        plan.style = as_large_as_the_window(axis);
        (plan.words, plan.rules) = (Vec::new(), None);
        live.plant(&mut plan);
        let mut watcher = Watcher::default();
        for step in 0..8 {
            let window = [300.0, grower.random.between(10, 500)];
            watcher.follow(&mut live, &plan, window, 2.0);
            let when = format!("seed {seed}, step {step}");
            watcher.expect_all_as_they_are(&mut live, &plan, &when);
            let changed = live.places(&plan, window, Grid::new(2.0));
            let fresh = places(&plan, window, Grid::new(2.0));
            assert!(
                are_near(&changed, &fresh),
                "{when}\n{}",
                format_differences(&plan, &changed, &fresh)
            );
            if grower.random.one_in(4) {
                grower.change(&mut plan, &mut live);
            }
        }
        kept += watcher.kept;
    }
    assert!(kept > count / 4, "{kept} boxes kept what is in them");
}
