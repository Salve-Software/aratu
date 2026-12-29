//! Compares random trees with taffy, and a tree after random changes with one built from scratch.

mod arranged;
mod both_ways;
mod groups;
mod joins;
mod laid_once;
mod plans;
mod seen;
mod taffy;

use std::rc::Rc;

use self::arranged::format_differences;
use self::taffy::{are_near, both_places, differ};
use crate::grid::Grid;
use crate::{Arrange, AvailableWidth, Axis, Joins, Length, Measure, Side, Style, Tree};
use plans::{FEATURES, Grower, NOT_IN_TAFFY, Plan, count, format_plan, nodes, rules_of, shrink};

const LINE: f32 = 10.0;
const SPACE: f32 = 4.0;

fn wrap_words(words: &[f32], width: f32) -> (f32, usize) {
    let (mut line, mut widest, mut lines) = (words[0], words[0], 1);
    for word in &words[1..] {
        if line + SPACE + word > width + 0.001 {
            (line, lines) = (*word, lines + 1);
        } else {
            line += SPACE + word;
        }
        widest = widest.max(line);
    }
    (widest, lines)
}

fn longest_word(words: &[f32]) -> f32 {
    words.iter().copied().fold(0.0, f32::max)
}

#[derive(Default)]
struct Words {
    of: Vec<Vec<f32>>,
    asked: usize,
}

impl Measure for Words {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        self.asked += 1;
        let words = &self.of[node];
        let width = match room {
            AvailableWidth::MinContent => longest_word(words),
            AvailableWidth::MaxContent => f32::INFINITY,
            AvailableWidth::Definite(width) => width,
        };
        wrap_words(words, width).0.ceil()
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.asked += 1;
        LINE * wrap_words(&self.of[node], width).1 as f32
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        LINE * 0.75
    }
}

#[derive(Default)]
struct LiveTree {
    tree: Tree,
    words: Words,
    free: Vec<usize>,
    touched: Vec<usize>,
}

impl LiveTree {
    fn plant(&mut self, plan: &mut Plan) -> usize {
        plan.node = self.free.pop().unwrap_or(self.words.of.len());
        if plan.node == self.words.of.len() {
            self.words.of.push(Vec::new());
        }
        self.words.of[plan.node].clone_from(&plan.words);
        self.tree
            .insert(plan.node, plan.style, !plan.words.is_empty());
        if let Some(rules) = rules_of(plan) {
            self.tree.arrange(plan.node, Some(rules));
        }
        if plan.joins != Joins::Nothing {
            self.tree.join(plan.node, plan.joins);
        }
        let children = plan.children.iter_mut().map(|child| self.plant(child));
        let children: Vec<usize> = children.collect();
        match children[..] {
            [first, .., last] if children.len() % 2 == 1 => {
                for pair in children.windows(2) {
                    self.tree.link(pair[0], pair[1]);
                }
                self.tree.adopt(plan.node, [first, last]);
            }
            _ => {
                for child in children {
                    self.tree.append(plan.node, child);
                }
            }
        }
        if plan.is_group {
            self.tree.join_as_children(plan.node);
        }
        plan.node
    }

    fn uproot(&mut self, plan: &Plan) {
        self.tree.detach(plan.node);
        let mut gone = Vec::new();
        nodes(plan, &mut gone);
        for node in gone {
            self.tree.remove(node);
            self.free.push(node);
        }
    }

    fn places(&mut self, plan: &Plan, window: [f32; 2], grid: Grid) -> Vec<[f32; 4]> {
        (self.tree).compute_on(grid, plan.node, window, &mut self.words);
        let mut all = Vec::new();
        nodes(plan, &mut all);
        all.into_iter().map(|node| self.tree.rect(node)).collect()
    }
}

fn places(plan: &Plan, window: [f32; 2], grid: Grid) -> Vec<[f32; 4]> {
    let (mut live, mut plan) = (LiveTree::default(), plan.clone());
    live.plant(&mut plan);
    live.places(&plan, window, grid)
}

fn seeds(count: u32) -> std::ops::Range<u32> {
    let asked = |name| {
        std::env::var(name)
            .ok()
            .map(|asked| asked.parse().expect("a number"))
    };
    let first = asked("FIRST_SEED").unwrap_or(0);
    first..first + asked("SEEDS").unwrap_or(count)
}

#[test]
fn taffy_lays_random_trees_out_the_same() {
    let window = [300.0, 400.0];
    for seed in seeds(20_000) {
        let plan = Grower::new(seed, FEATURES.to_vec()).grow(3);
        if differ(&plan, window) {
            let less = shrink(plan, |plan| differ(plan, window));
            let [ours, theirs] = both_places(&less, window);
            let plan = format_plan(&less, 0);
            panic!("seed {seed}\n{plan}ours {ours:?}\ntheirs {theirs:?}");
        }
    }
}

#[test]
fn a_tree_that_changed_is_laid_out_as_a_new_one() {
    for seed in seeds(4_000) {
        let mut grower = Grower::new(seed, [&FEATURES[..], &NOT_IN_TAFFY].concat());
        let (mut plan, mut live) = (grower.grow(3), LiveTree::default());
        live.plant(&mut plan);
        let (mut window, mut scale) = ([300.0, 400.0], 1.0);
        for step in 0..12 {
            let grid = Grid::new(scale);
            let changed = live.places(&plan, window, grid);
            let fresh = places(&plan, window, grid);
            let is_same = are_near(&changed, &fresh);
            assert!(
                is_same,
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
}

// The one that changes was measured for the box around it, which is in a tree apart, and not placed.
fn width_of_a_box_that_was_only_measured(rules: Option<&Rc<dyn Arrange>>) -> f32 {
    let row = Style::new(Axis::Horizontal);
    let sized = |width: f32| {
        let mut style = row;
        style.set(Side::Width, Length::Points(width));
        style
    };
    let mut tree = Tree::new();
    let [root, around, inside, group, content, apart] = [0, 1, 2, 3, 4, 5];
    for node in [root, around, inside, group, apart] {
        tree.insert(node, row, false);
        tree.arrange(node, rules.cloned());
    }
    tree.insert(content, sized(100.0), false);
    let compute = |tree: &mut Tree| {
        tree.compute(root, [300.0, 400.0], 1.0, &mut ());
    };
    tree.append(root, around);
    tree.append(around, inside);
    compute(&mut tree);

    tree.detach(around);
    tree.append(apart, around);
    tree.append(group, content);
    tree.append(inside, group);
    compute(&mut tree);
    tree.restyle(content, sized(20.0));
    tree.detach(group);
    tree.append(root, group);
    compute(&mut tree);
    tree.rect(group)[2]
}

#[test]
fn a_box_that_was_only_measured_is_measured_again_once_it_changes() {
    assert_eq!(width_of_a_box_that_was_only_measured(None), 20.0);
    for rules in arranged::line::BOTH {
        let rules: Rc<dyn Arrange> = Rc::new(rules);
        assert_eq!(width_of_a_box_that_was_only_measured(Some(&rules)), 20.0);
    }
}

#[test]
fn a_deep_tree_measures_each_text_a_few_times() {
    for seed in seeds(200) {
        let mut grower = Grower::new(seed, [&FEATURES[..], &NOT_IN_TAFFY].concat());
        let mut plan = grower.grow(0);
        for _ in 0..100 {
            let mut above = grower.grow(0);
            (above.words, above.style.hidden) = (Vec::new(), false);
            above.children = vec![plan, grower.grow(0)];
            plan = above;
        }
        let mut live = LiveTree::default();
        live.plant(&mut plan);
        live.places(&plan, [300.0, 400.0], Grid::default());
        let (asked, boxes) = (live.words.asked, count(&plan));
        assert!(asked <= 4 * boxes, "seed {seed}: {asked} for {boxes} boxes");
    }
}
