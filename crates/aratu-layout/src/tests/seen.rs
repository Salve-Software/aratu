//! Whoever looks only at what changed, and at what the layout tells, sees each box where it is.

use std::collections::{HashMap, HashSet};

use super::arranged::line::Line;
use super::plans::{FEATURES, Grower, NOT_IN_TAFFY, Plan, format_plan, nodes};
use super::{LiveTree, seeds};
use crate::{Style, Tree};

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
            self.seen.insert(node, seen);
            pending.extend(tree.children(node).map(|child| (child, corner, has_moved)));
        }
    }

    fn follow(&mut self, live: &mut LiveTree, plan: &Plan, window: [f32; 2], scale: f32) {
        let changed = self.changed(plan, &std::mem::take(&mut live.touched));
        let is_told = (live.tree).compute(plan.node, window, scale, &mut live.words);
        self.look(&mut live.tree, plan.node, &changed, is_told);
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
            let mut anew = Watcher::default();
            anew.look(&mut live.tree, plan.node, &HashSet::new(), false);
            let mut all = Vec::new();
            nodes(&plan, &mut all);
            for node in all {
                if !is_shown(&live.tree, node) {
                    let size = watcher.seen.get(&node).map(|seen| seen.size);
                    let is_gone = size.is_none_or(|size| size == [0.0; 2]);
                    assert!(is_gone, "seed {seed}, step {step}, {node} is hidden");
                    continue;
                }
                assert_eq!(
                    watcher.seen.get(&node),
                    anew.seen.get(&node),
                    "seed {seed}, step {step}, {node} in\n{}",
                    format_plan(&plan, 0)
                );
            }
            for _ in 0..grower.random.below(4) {
                grower.change(&mut plan, &mut live);
            }
            if grower.random.one_in(6) {
                window = [0; 2].map(|_| grower.random.between(100, 500));
            }
        }
    }
}
