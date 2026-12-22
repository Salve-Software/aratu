//! Random trees, which taffy must lay out the same, and random changes, which must leave no trace.

mod plans;
mod theirs;

use crate::{Contents, Room, Tree};
use plans::{FEATURES, Grower, OWN, Plan, count, least, nodes, show};
use theirs::{are_near, differ};

const LINE: f32 = 10.0;
const SPACE: f32 = 4.0;

/// How wide the widest line of a text is, broken where a width says, and how many lines it has.
fn broken(words: &[f32], width: f32) -> (f32, usize) {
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

fn longest(words: &[f32]) -> f32 {
    words.iter().copied().fold(0.0, f32::max)
}

#[derive(Default)]
struct Words {
    of: Vec<Vec<f32>>,
    asked: usize,
}

impl Contents for Words {
    fn width(&mut self, node: usize, room: Room) -> f32 {
        self.asked += 1;
        let words = &self.of[node];
        let width = match room {
            Room::Least => longest(words),
            Room::Most => f32::INFINITY,
            Room::Within(width) => width,
        };
        broken(words, width).0.ceil()
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.asked += 1;
        LINE * broken(&self.of[node], width).1 as f32
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        LINE * 0.75
    }
}

/// A tree that lives through changes, and the slots it is not using.
#[derive(Default)]
struct Live {
    tree: Tree,
    words: Words,
    free: Vec<usize>,
}

impl Live {
    fn plant(&mut self, plan: &mut Plan) -> usize {
        plan.node = self.free.pop().unwrap_or(self.words.of.len());
        if plan.node == self.words.of.len() {
            self.words.of.push(Vec::new());
        }
        self.words.of[plan.node].clone_from(&plan.words);
        self.tree
            .insert(plan.node, plan.style, !plan.words.is_empty());
        for child in &mut plan.children {
            let child = self.plant(child);
            self.tree.append(plan.node, child);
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

    fn places(&mut self, plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
        self.tree.compute(plan.node, window, &mut self.words);
        let mut all = Vec::new();
        nodes(plan, &mut all);
        all.into_iter().map(|node| self.tree.place(node)).collect()
    }
}

fn places(plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
    let (mut live, mut plan) = (Live::default(), plan.clone());
    live.plant(&mut plan);
    live.places(&plan, window)
}

/// How many seeds to try, more if the environment says so.
fn seeds(count: u32) -> std::ops::Range<u32> {
    let asked = std::env::var("SEEDS").ok();
    0..asked.map_or(count, |asked| asked.parse().expect("a count"))
}

#[test]
fn taffy_lays_random_trees_out_the_same() {
    let window = [300.0, 400.0];
    for seed in seeds(20_000) {
        let plan = Grower::new(seed, FEATURES.to_vec()).grow(3);
        if differ(&plan, window) {
            let less = least(plan, |plan| differ(plan, window));
            panic!("seed {seed}\n{}", show(&less, 0));
        }
    }
}

#[test]
fn a_tree_that_changed_is_laid_out_as_a_new_one() {
    for seed in seeds(4_000) {
        let mut grower = Grower::new(seed, [&FEATURES[..], &OWN].concat());
        let (mut plan, mut live) = (grower.grow(3), Live::default());
        live.plant(&mut plan);
        let mut window = [300.0, 400.0];
        for step in 0..12 {
            let (changed, fresh) = (live.places(&plan, window), places(&plan, window));
            let is_same = are_near(&changed, &fresh);
            assert!(is_same, "seed {seed}, step {step}\n{}", show(&plan, 0));
            for _ in 0..grower.random.below(4) {
                grower.change(&mut plan, &mut live);
            }
            if grower.random.one_in(6) {
                window = [0; 2].map(|_| grower.random.between(100, 500));
            }
        }
    }
}

#[test]
fn a_deep_tree_measures_each_text_a_few_times() {
    for seed in seeds(200) {
        let mut grower = Grower::new(seed, [&FEATURES[..], &OWN].concat());
        let mut plan = grower.grow(0);
        for _ in 0..100 {
            let mut above = grower.grow(0);
            (above.words, above.style.hidden) = (Vec::new(), false);
            above.children = vec![plan, grower.grow(0)];
            plan = above;
        }
        let mut live = Live::default();
        live.plant(&mut plan);
        live.places(&plan, [300.0, 400.0]);
        let (asked, boxes) = (live.words.asked, count(&plan));
        assert!(asked <= 4 * boxes, "seed {seed}: {asked} for {boxes} boxes");
    }
}
