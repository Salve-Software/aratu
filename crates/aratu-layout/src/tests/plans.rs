//! Trees at random, what to change in one, and the least of them that still fails.

use super::Live;
use crate::{Align, Axis, Justify, Length, Side, Style};

const SIDES: [Side; 11] = [
    Side::Width,
    Side::Height,
    Side::LeastWidth,
    Side::LeastHeight,
    Side::MostWidth,
    Side::MostHeight,
    Side::Left,
    Side::Top,
    Side::Right,
    Side::Bottom,
    Side::Basis,
];

/// A box as plain data: a text if it has words, by their widths.
#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub(super) style: Style,
    pub(super) words: Vec<f32>,
    pub(super) children: Vec<Plan>,
    pub(super) node: usize,
}

pub(super) struct Random(u32);

impl Random {
    pub(super) fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    pub(super) fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    pub(super) fn between(&mut self, least: u32, most: u32) -> f32 {
        (least + self.below(most - least + 1)) as f32
    }
}

pub(super) const FEATURES: [&str; 12] = [
    "align", "justify", "parts", "limits", "flex", "wrap", "apart", "hidden", "moved", "floats",
    "scroll", "baseline",
];

/// What is ours to decide, because taffy does it by halves.
pub(super) const OWN: [&str; 2] = ["ratio", "piles"];

pub(super) struct Grower {
    pub(super) random: Random,
    features: Vec<&'static str>,
}

impl Grower {
    pub(super) fn new(seed: u32, features: Vec<&'static str>) -> Self {
        Self {
            random: Random(seed.wrapping_mul(7919).wrapping_add(1)),
            features,
        }
    }

    fn has(&mut self, feature: &str, one_in: u32) -> bool {
        self.features.contains(&feature) && self.random.one_in(one_in)
    }

    fn length(&mut self, least: u32, most: u32) -> Length {
        match self.has("parts", 3) {
            true => Length::Part(self.random.pick(&[0.25, 0.5, 1.0])),
            false => Length::Points(self.random.between(least, most)),
        }
    }

    pub(super) fn grow(&mut self, depth: u32) -> Plan {
        let mut plan = Plan::default();
        let style = &mut plan.style;
        style.direction = self.random.pick(&[Axis::Across, Axis::Down]);
        for (side, least, most) in [(Side::Width, 5, 200), (Side::Height, 5, 90)] {
            if self.random.one_in(3) {
                style.set(side, self.length(least, most));
            }
        }
        if self.has("limits", 4) {
            for (side, least, most) in [
                (Side::LeastWidth, 24, 60),
                (Side::LeastHeight, 24, 60),
                (Side::MostWidth, 60, 160),
                (Side::MostHeight, 60, 160),
            ] {
                if self.random.one_in(3) {
                    style.set(side, self.length(least, most));
                }
            }
        }
        if self.random.one_in(3) {
            style.padding = [0; 4].map(|_| self.random.between(0, 12));
        }
        if self.random.one_in(3) {
            style.gap = self.random.between(1, 12);
        }
        let aligns = [Align::Stretch, Align::Start, Align::Center, Align::End];
        if self.has("align", 2) {
            style.align = self.random.pick(&aligns);
        }
        if self.has("align", 5) {
            style.align_self = Some(self.random.pick(&aligns));
        }
        if self.has("baseline", 4) {
            style.align = Align::Baseline;
        }
        if self.has("justify", 2) {
            style.justify = self.random.pick(&[
                Justify::Center,
                Justify::End,
                Justify::Between,
                Justify::Around,
                Justify::Evenly,
            ]);
        }
        if self.features.contains(&"flex") {
            style.grow = self.random.pick(&[0.0, 0.0, 0.0, 1.0, 2.0]);
            style.shrink = self.random.pick(&[0.0, 1.0, 1.0, 1.0, 3.0]);
        }
        style.wraps = self.has("wrap", 3) && style.direction == Axis::Across;
        style.wraps |= self.has("piles", 4) && style.direction == Axis::Down;
        if self.has("ratio", 5) {
            style.ratio = self.random.pick(&[0.5, 1.0, 1.75]);
        }
        style.hidden = self.has("hidden", 12);
        style.margin_auto = self.has("floats", 8);
        if self.has("scroll", 8) {
            style.scrolls = Some(style.direction);
        }
        style.absolute = self.has("apart", 6);
        if style.absolute || self.has("moved", 8) {
            for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
                if self.random.one_in(2) {
                    style.set(side, self.length(0, 30));
                }
            }
        }
        if depth == 0 || self.random.one_in(3) {
            let count = self.random.below(7);
            plan.words = (0..count).map(|_| self.random.between(5, 60)).collect();
        } else {
            let count = self.random.below(5);
            plan.children = (0..count).map(|_| self.grow(depth - 1)).collect();
        }
        plan
    }
}

impl Grower {
    pub(super) fn change(&mut self, plan: &mut Plan, live: &mut Live) {
        let mut at = self.random.below(count(plan) as u32) as usize;
        let it = walk(plan, &mut at).expect("a box that is there");
        let node = it.node;
        match self.random.below(6) {
            0 | 1 if !it.words.is_empty() => {
                let count = 1 + self.random.below(7);
                it.words = (0..count).map(|_| self.random.between(5, 60)).collect();
                live.words.of[node].clone_from(&it.words);
                live.tree.mark(node);
            }
            2 => {
                it.style = self.grow(0).style;
                live.tree.restyle(node, it.style);
            }
            3 if it.words.is_empty() => {
                let mut child = self.grow(1);
                let grown = live.plant(&mut child);
                live.tree.append(node, grown);
                it.children.push(child);
            }
            4 if !it.children.is_empty() => {
                let child = self.random.below(it.children.len() as u32) as usize;
                live.uproot(&it.children.remove(child));
            }
            5 => {
                let turn = self.random.below(it.children.len().max(1) as u32) as usize;
                it.children.rotate_left(turn);
                let order = it.children.iter().map(|child| child.node);
                live.tree.arrange(node, order);
            }
            _ => {}
        }
    }
}

pub(super) fn nodes(plan: &Plan, all: &mut Vec<usize>) {
    all.push(plan.node);
    for child in &plan.children {
        nodes(child, all);
    }
}

/// Every plan that is this one with something less.
fn lesser(plan: &Plan) -> Vec<Plan> {
    let mut all = Vec::new();
    for at in 0..plan.children.len() {
        let mut less = plan.clone();
        less.children.remove(at);
        all.push(less);
        all.push(plan.children[at].clone());
        for child in lesser(&plan.children[at]) {
            let mut less = plan.clone();
            less.children[at] = child;
            all.push(less);
        }
    }
    for at in 0..plan.words.len() {
        let mut less = plan.clone();
        less.words.remove(at);
        all.push(less);
    }
    let plain = Style::new(plan.style.direction);
    let mut resets: Vec<Style> = vec![plain];
    for side in SIDES {
        let mut style = plan.style;
        style.set(side, Length::Auto);
        resets.push(style);
    }
    let simpler: [fn(&mut Style); 13] = [
        |style| style.padding = [0.0; 4],
        |style| style.gap = 0.0,
        |style| style.grow = 0.0,
        |style| style.shrink = 0.0,
        |style| style.ratio = 0.0,
        |style| style.justify = Justify::Start,
        |style| style.align = Align::Stretch,
        |style| style.align_self = None,
        |style| style.scrolls = None,
        |style| style.wraps = false,
        |style| style.absolute = false,
        |style| style.hidden = false,
        |style| style.margin_auto = false,
    ];
    for simplify in simpler {
        let mut style = plan.style;
        simplify(&mut style);
        resets.push(style);
    }
    for style in resets.into_iter().filter(|style| *style != plan.style) {
        all.push(Plan {
            style,
            ..plan.clone()
        });
    }
    all
}

/// The least plan that fails as this one does.
pub(super) fn least(mut plan: Plan, fails: impl Fn(&Plan) -> bool) -> Plan {
    while let Some(less) = lesser(&plan).into_iter().find(|less| fails(less)) {
        plan = less;
    }
    plan
}

/// A plan as lines, each box deeper than the one it is in.
pub(super) fn show(plan: &Plan, depth: usize) -> String {
    let style = &plan.style;
    let lengths = SIDES.map(|side| match style.length(side) {
        Length::Auto => String::new(),
        length => format!(" {side:?}={length:?}"),
    });
    let mut out = format!("{}{:?}", "  ".repeat(depth), style.direction);
    out += &lengths.concat();
    out += &format!(
        " padding={:?} gap={} grow={} shrink={} ratio={} {:?} {:?} {:?} scrolls={:?} wraps={} \
         absolute={} hidden={} floats={} {:?}\n",
        style.padding,
        style.gap,
        style.grow,
        style.shrink,
        style.ratio,
        style.justify,
        style.align,
        style.align_self,
        style.scrolls,
        style.wraps,
        style.absolute,
        style.hidden,
        style.margin_auto,
        plan.words
    );
    for child in &plan.children {
        out += &show(child, depth + 1);
    }
    out
}

/// The box of a plan that is `at` steps into it, or as many as there are.
fn walk<'a>(plan: &'a mut Plan, at: &mut usize) -> Option<&'a mut Plan> {
    if *at == 0 {
        return Some(plan);
    }
    *at -= 1;
    plan.children.iter_mut().find_map(|child| walk(child, at))
}

pub(super) fn count(plan: &Plan) -> usize {
    1 + plan.children.iter().map(count).sum::<usize>()
}
