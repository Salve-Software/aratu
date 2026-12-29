//! Random trees, and how to shrink one that fails.

use std::fmt::Write;
use std::rc::Rc;

use super::LiveTree;
use super::arranged::line::Line;
use crate::{Align, Arrange, Axis, Joins, Justify, Length, Scrolls, Shrink, Side, Style};

const SIDES: [Side; 21] = [
    Side::Width,
    Side::Height,
    Side::MinWidth,
    Side::MinHeight,
    Side::MaxWidth,
    Side::MaxHeight,
    Side::Left,
    Side::Top,
    Side::Right,
    Side::Bottom,
    Side::Basis,
    Side::MarginLeft,
    Side::MarginTop,
    Side::MarginRight,
    Side::MarginBottom,
    Side::PaddingLeft,
    Side::PaddingTop,
    Side::PaddingRight,
    Side::PaddingBottom,
    Side::ColumnGap,
    Side::RowGap,
];

#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub(super) style: Style,
    pub(super) words: Vec<f32>,
    pub(super) children: Vec<Plan>,
    pub(super) node: usize,
    pub(super) rules: Option<Line>,
    pub(super) joins: Joins,
    pub(super) is_group: bool,
}

pub(super) struct Random(u32);

impl Random {
    pub(super) fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(7919).wrapping_add(1))
    }

    pub(super) fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    pub(super) fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    pub(super) fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    pub(super) fn between(&mut self, least: u32, most: u32) -> f32 {
        (least + self.below(most - least + 1)) as f32
    }
}

pub(super) const FEATURES: [&str; 15] = [
    "align",
    "justify",
    "parts",
    "limits",
    "flex",
    "wrap",
    "apart",
    "hidden",
    "moved",
    "floats",
    "scroll",
    "baseline",
    "margins",
    "reversed",
    "spaces in parts",
];

pub(super) const NOT_IN_TAFFY: [&str; 5] = ["ratio", "piles", "content", "both ways", "joins"];

pub(super) struct Grower {
    pub(super) random: Random,
    features: Vec<&'static str>,
}

impl Grower {
    pub(super) fn new(seed: u32, features: Vec<&'static str>) -> Self {
        Self {
            random: Random::new(seed),
            features,
        }
    }

    fn has(&mut self, feature: &str, one_in: u32) -> bool {
        self.features.contains(&feature) && self.random.one_in(one_in)
    }

    fn length(&mut self, least: u32, most: u32) -> Length {
        if self.has("parts", 3) {
            Length::Fraction(self.random.pick(&[0.25, 0.5, 1.0]))
        } else {
            Length::Points(self.random.between(least, most))
        }
    }

    fn space(&mut self) -> Length {
        if self.has("spaces in parts", 3) {
            Length::Fraction(self.random.pick(&[0.05, 0.125, 0.25]))
        } else {
            Length::Points(self.random.between(0, 12))
        }
    }

    fn scrolls(&mut self, direction: Axis) -> Scrolls {
        if self.has("both ways", 6) {
            Scrolls::BothWays
        } else if self.has("scroll", 8) {
            direction.into()
        } else {
            Scrolls::Nowhere
        }
    }

    fn joins(&mut self) -> Joins {
        if !self.has("joins", 2) {
            return Joins::Nothing;
        }
        let ways = [Joins::Neighbors, Joins::Edges, Joins::Edges];
        self.random.pick(&ways)
    }

    fn flex(&mut self, style: &mut Style) {
        style.shrink = 0.0.into();
        if self.features.contains(&"flex") {
            style.grow = self.random.pick(&[0.0, 0.0, 0.0, 1.0, 2.0]);
            let by_factor = [0.0, 1.0, 1.0, 3.0].map(Shrink::from);
            let shrinks = [&[Shrink::BY_SIZE], &by_factor[..]].concat();
            style.shrink = self.random.pick(&shrinks);
        }
    }

    pub(super) fn grow(&mut self, depth: u32) -> Plan {
        let mut plan = Plan::default();
        let style = &mut plan.style;
        style.direction = self.random.pick(&[Axis::Horizontal, Axis::Vertical]);
        for (side, least, most) in [(Side::Width, 5, 200), (Side::Height, 5, 90)] {
            if self.random.one_in(3) {
                style.set(side, self.length(least, most));
            }
        }
        if self.has("limits", 4) {
            for (side, least, most) in [
                (Side::MinWidth, 24, 60),
                (Side::MinHeight, 24, 60),
                (Side::MaxWidth, 60, 160),
                (Side::MaxHeight, 60, 160),
            ] {
                if self.random.one_in(3) {
                    style.set(side, self.length(least, most));
                }
            }
        }
        for sides in [&Side::PADDINGS[..], &Side::GAPS] {
            if self.random.one_in(3) {
                for side in sides {
                    style.set(*side, self.space());
                }
            }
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
                Justify::SpaceBetween,
                Justify::SpaceAround,
                Justify::SpaceEvenly,
            ]);
        }
        self.flex(style);
        if self.has("grow", 4) {
            style.grow = self.random.pick(&[1.0, 2.0]);
        }
        style.wraps = self.has("wrap", 3) && style.direction == Axis::Horizontal;
        style.wraps |= self.has("piles", 4) && style.direction == Axis::Vertical;
        if self.has("ratio", 5) {
            style.ratio = self.random.pick(&[0.5, 1.0, 1.75]);
        }
        style.hidden = self.has("hidden", 12);
        if self.has("floats", 8) {
            for side in Side::MARGINS {
                style.set(side, Length::Auto);
            }
        }
        if self.has("margins", 4) {
            for side in Side::MARGINS {
                let margin = match self.random.below(8) {
                    0..3 => continue,
                    3 => Length::Auto,
                    4 => self.length(1, 30),
                    5 => Length::Points(-self.random.between(1, 12)),
                    _ => Length::Points(self.random.between(1, 16)),
                };
                style.set(side, margin);
            }
        }
        style.reversed = self.has("reversed", 6);
        style.scrolls = self.scrolls(style.direction);
        plan.rules = self.has("rules", 2).then(|| Line {
            is_at_once: self.random.one_in(2),
        });
        plan.joins = self.joins();
        let style = &mut plan.style;
        style.absolute = self.has("apart", 6);
        if style.absolute || self.has("moved", 8) {
            for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
                if self.random.one_in(2) {
                    style.set(side, self.length(0, 30));
                }
            }
        }
        style.max_content = self.has("content", 3);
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
    fn move_elsewhere(&mut self, plan: &mut Plan, live: &mut LiveTree) {
        let from = nth_node(plan, &mut (self.random.below(count(plan) as u32) as usize));
        let from = from.filter(|from| !from.children.is_empty());
        let Some(from) = from else { return };
        let child = self.random.below(from.children.len() as u32) as usize;
        let mut moved = from.children.remove(child);
        live.tree.detach(moved.node);
        if self.random.one_in(2) {
            moved = self.wrapped(moved, live);
        }
        let mut at = self.random.below(count(plan) as u32) as usize;
        let into = nth_node(plan, &mut at).filter(|into| into.words.is_empty());
        let into = match into {
            Some(into) => into.node,
            None => plan.node,
        };
        let into = with_node(plan, into);
        let place = self.random.below(into.children.len() as u32 + 1) as usize;
        match into.children.get(place) {
            Some(next) => live.tree.insert_before(next.node, moved.node),
            None => live.tree.append(into.node, moved.node),
        }
        into.children.insert(place, moved);
    }

    fn wrapped(&mut self, inner: Plan, live: &mut LiveTree) -> Plan {
        let mut around = self.grow(0);
        around.words = Vec::new();
        live.plant(&mut around);
        live.tree.adopt(around.node, [inner.node; 2]);
        around.children = vec![inner];
        around
    }

    pub(super) fn change(&mut self, plan: &mut Plan, live: &mut LiveTree) {
        if self.random.one_in(8) {
            return self.move_elsewhere(plan, live);
        }
        let mut at = self.random.below(count(plan) as u32) as usize;
        let it = nth_node(plan, &mut at).expect("a box that is there");
        let node = it.node;
        live.touched.push(node);
        let among =
            |live: &mut LiveTree, others: &[Plan], at: usize, child: usize| match others.get(at) {
                Some(next) => live.tree.insert_before(next.node, child),
                None => live.tree.append(node, child),
            };
        match self.random.below(7) {
            0 | 1 if !it.words.is_empty() => {
                let count = 1 + self.random.below(7);
                it.words = (0..count).map(|_| self.random.between(5, 60)).collect();
                live.words.of[node].clone_from(&it.words);
                live.tree.mark_dirty(node);
            }
            2 => {
                let Plan {
                    style,
                    rules,
                    joins,
                    ..
                } = self.grow(0);
                if it.joins != joins {
                    it.joins = joins;
                    live.tree.join(node, joins);
                    if self.random.one_in(2) {
                        return;
                    }
                }
                it.style = style;
                live.tree.restyle(node, it.style);
                if it.rules != rules && it.words.is_empty() {
                    it.rules = rules;
                    live.tree.arrange(node, rules_of(it));
                }
            }
            3 if it.words.is_empty() => {
                let mut child = self.grow(1);
                let grown = live.plant(&mut child);
                let place = self.random.below(it.children.len() as u32 + 1) as usize;
                among(live, &it.children, place, grown);
                it.children.insert(place, child);
            }
            4 if !it.children.is_empty() => {
                let child = self.random.below(it.children.len() as u32) as usize;
                live.uproot(&it.children.remove(child));
            }
            5 => {
                let turn = self.random.below(it.children.len().max(1) as u32) as usize;
                it.children.rotate_left(turn);
                let order = it.children.iter().map(|child| child.node);
                live.tree.set_children(node, order);
            }
            6 if !it.children.is_empty() => {
                let count = it.children.len() as u32;
                let child = it.children.remove(self.random.below(count) as usize);
                live.tree.detach(child.node);
                let place = self.random.below(count) as usize;
                among(live, &it.children, place, child.node);
                it.children.insert(place, child);
            }
            _ => {}
        }
    }
}

pub(super) fn rules_of(plan: &Plan) -> Option<Rc<dyn Arrange>> {
    let rules = plan.rules.filter(|_| plan.words.is_empty())?;
    Some(Rc::new(rules))
}

fn with_node(plan: &mut Plan, node: usize) -> &mut Plan {
    if plan.node == node {
        return plan;
    }
    let has_it = |child: &Plan| {
        let mut all = Vec::new();
        nodes(child, &mut all);
        all.contains(&node)
    };
    let child = plan.children.iter().position(has_it);
    with_node(
        &mut plan.children[child.expect("a box that is there")],
        node,
    )
}

pub(super) fn nodes(plan: &Plan, all: &mut Vec<usize>) {
    all.push(plan.node);
    for child in &plan.children {
        nodes(child, all);
    }
}

fn shrink_candidates(plan: &Plan) -> Vec<Plan> {
    let mut all = Vec::new();
    for at in 0..plan.children.len() {
        let mut less = plan.clone();
        less.children.remove(at);
        all.push(less);
        all.push(plan.children[at].clone());
        for child in shrink_candidates(&plan.children[at]) {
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
        style.set(side, plain.length(side));
        resets.push(style);
    }
    let simpler: [fn(&mut Style); 14] = [
        |style| style.set_padding([0.0; 4]),
        |style| style.set_gaps([0.0; 2]),
        |style| style.reversed = false,
        |style| style.grow = 0.0,
        |style| style.shrink = Shrink::BY_SIZE,
        |style| style.ratio = 0.0,
        |style| style.justify = Justify::Start,
        |style| style.align = Align::Stretch,
        |style| style.align_self = None,
        |style| style.scrolls = Scrolls::Nowhere,
        |style| style.wraps = false,
        |style| style.absolute = false,
        |style| style.max_content = false,
        |style| style.hidden = false,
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

pub(super) fn shrink(mut plan: Plan, fails: impl Fn(&Plan) -> bool) -> Plan {
    while let Some(less) = shrink_candidates(&plan)
        .into_iter()
        .find(|less| fails(less))
    {
        plan = less;
    }
    plan
}

pub(super) fn format_plan(plan: &Plan, depth: usize) -> String {
    let style = &plan.style;
    let lengths = SIDES.map(|side| match style.length(side) {
        length if length == Style::default().length(side) => String::new(),
        length => format!(" {side:?}={length:?}"),
    });
    let mut out = format!("{}{:?}", "  ".repeat(depth), style.direction);
    out += &lengths.concat();
    let _ = writeln!(
        out,
        " rules={:?} joins={:?} reversed={} grow={} shrink={:?} ratio={} {:?} {:?} {:?} scrolls={:?} \
         wraps={} absolute={} max_content={} hidden={} {:?}",
        plan.rules,
        plan.joins,
        style.reversed,
        style.grow,
        style.shrink,
        style.ratio,
        style.justify,
        style.align,
        style.align_self,
        style.scrolls,
        style.wraps,
        style.absolute,
        style.max_content,
        style.hidden,
        plan.words
    );
    for child in &plan.children {
        out += &format_plan(child, depth + 1);
    }
    out
}

fn nth_node<'a>(plan: &'a mut Plan, at: &mut usize) -> Option<&'a mut Plan> {
    if *at == 0 {
        return Some(plan);
    }
    *at -= 1;
    plan.children
        .iter_mut()
        .find_map(|child| nth_node(child, at))
}

pub(super) fn count(plan: &Plan) -> usize {
    1 + plan.children.iter().map(count).sum::<usize>()
}
