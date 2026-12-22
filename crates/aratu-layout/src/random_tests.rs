//! Random trees, which taffy must lay out the same, and random changes, which must leave no trace.

use taffy::prelude::{
    AlignItems, AvailableSpace, Display, FlexDirection, FlexWrap, FromLength, FromPercent,
    JustifyContent, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, TaffyAuto,
    TaffyTree, length, percent,
};
use taffy::style::Overflow;

use crate::{Align, Axis, Contents, Justify, Length, Room, Side, Style, Tree};

const LINE: f32 = 10.0;
const SPACE: f32 = 4.0;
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
struct Plan {
    style: Style,
    words: Vec<f32>,
    children: Vec<Plan>,
    node: usize,
}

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

fn nodes(plan: &Plan, all: &mut Vec<usize>) {
    all.push(plan.node);
    for child in &plan.children {
        nodes(child, all);
    }
}

fn places(plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
    let (mut live, mut plan) = (Live::default(), plan.clone());
    live.plant(&mut plan);
    live.places(&plan, window)
}

fn theirs(style: &Style) -> taffy::Style {
    let limits = |across, down| Size {
        width: asked(style.length(across)),
        height: asked(style.length(down)),
    };
    let inset = |side| asked::<LengthPercentageAuto>(style.length(side));
    let align = |align| match align {
        Align::Stretch => AlignItems::STRETCH,
        Align::Start => AlignItems::FLEX_START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::FLEX_END,
        Align::Baseline => AlignItems::BASELINE,
    };
    let [left, top, right, bottom] = style.padding.map(LengthPercentage::length);
    let mut overflow = taffy::Point {
        x: Overflow::Visible,
        y: Overflow::Visible,
    };
    match style.scrolls {
        Some(Axis::Across) => overflow.x = Overflow::Scroll,
        Some(Axis::Down) => overflow.y = Overflow::Scroll,
        None => {}
    }
    taffy::Style {
        display: if style.hidden {
            Display::None
        } else {
            Display::Flex
        },
        position: if style.absolute {
            Position::Absolute
        } else {
            Position::Relative
        },
        flex_direction: match style.direction {
            Axis::Across => FlexDirection::Row,
            Axis::Down => FlexDirection::Column,
        },
        flex_wrap: if style.wraps {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        overflow,
        size: Size {
            width: asked(style.length(Side::Width)),
            height: asked(style.length(Side::Height)),
        },
        min_size: limits(Side::LeastWidth, Side::LeastHeight),
        max_size: limits(Side::MostWidth, Side::MostHeight),
        inset: Rect {
            left: inset(Side::Left),
            top: inset(Side::Top),
            right: inset(Side::Right),
            bottom: inset(Side::Bottom),
        },
        margin: match style.margin_auto {
            true => Rect::auto(),
            false => Rect::zero(),
        },
        padding: Rect {
            left,
            right,
            top,
            bottom,
        },
        gap: Size::length(style.gap),
        flex_basis: asked(style.length(Side::Basis)),
        flex_grow: style.grow,
        flex_shrink: style.shrink,
        aspect_ratio: (style.ratio > 0.0).then_some(style.ratio),
        align_items: align(style.align),
        align_self: style.align_self.map(align),
        justify_content: match style.justify {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::FLEX_END,
            Justify::Between => JustifyContent::SPACE_BETWEEN,
            Justify::Around => JustifyContent::SPACE_AROUND,
            Justify::Evenly => JustifyContent::SPACE_EVENLY,
        },
        ..taffy::Style::default()
    }
}

fn asked<T: TaffyAuto + FromLength + FromPercent>(asked: Length) -> T {
    match asked {
        Length::Auto => T::AUTO,
        Length::Points(points) => length(points),
        Length::Part(part) => percent(part),
    }
}

fn transplant(plan: &Plan, tree: &mut TaffyTree<Vec<f32>>, all: &mut Vec<taffy::NodeId>) {
    let style = theirs(&plan.style);
    let node = match plan.words.is_empty() {
        true => tree.new_leaf(style),
        false => tree.new_leaf_with_context(style, plan.words.clone()),
    };
    let node = node.expect("a leaf");
    all.push(node);
    for child in &plan.children {
        let at = all.len();
        transplant(child, tree, all);
        tree.add_child(node, all[at]).expect("a child");
    }
}

fn their_places(plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
    let mut tree = TaffyTree::new();
    tree.disable_rounding();
    let mut all = Vec::new();
    transplant(plan, &mut tree, &mut all);
    let space = Size {
        width: AvailableSpace::Definite(window[0]),
        height: AvailableSpace::Definite(window[1]),
    };
    tree.compute_layout_with_measure(all[0], space, |input, _, words, style| {
        let mut output = taffy::compute_leaf_layout(
            input,
            style,
            |_, _| 0.0,
            |known, available| {
                let Some(words) = &words else {
                    return Size::ZERO;
                };
                let room = match available.width {
                    AvailableSpace::Definite(width) if known.width.is_some() => width,
                    AvailableSpace::Definite(width) => width.max(longest(words)),
                    AvailableSpace::MinContent => longest(words),
                    AvailableSpace::MaxContent => f32::INFINITY,
                };
                let (widest, lines) = broken(words, room);
                Size {
                    width: widest.ceil(),
                    height: LINE * lines as f32,
                }
            },
        );
        if words.is_some() {
            let top = style.padding.top.into_raw().value();
            output.baselines = taffy::Baselines::from_first(Some(top + LINE * 0.75));
        }
        output
    })
    .expect("a tree");
    all.iter()
        .map(|node| {
            let layout = tree.unrounded_layout(*node);
            let (at, size) = (layout.location, layout.size);
            [at.x, at.y, size.width, size.height]
        })
        .collect()
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }

    fn between(&mut self, least: u32, most: u32) -> f32 {
        (least + self.below(most - least + 1)) as f32
    }
}

const FEATURES: [&str; 12] = [
    "align", "justify", "parts", "limits", "flex", "wrap", "apart", "hidden", "moved", "floats",
    "scroll", "baseline",
];

/// What is ours to decide, because taffy does it by halves.
const OWN: [&str; 2] = ["ratio", "piles"];

struct Grower {
    random: Random,
    features: Vec<&'static str>,
}

impl Grower {
    fn new(seed: u32, features: Vec<&'static str>) -> Self {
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

    fn grow(&mut self, depth: u32) -> Plan {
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

/// What is known of the box above one: whether its width is given, and whether anything shrinks.
#[derive(Clone, Copy)]
struct Above<'a> {
    style: &'a Style,
    known: bool,
    bends: bool,
}

fn bends(plan: &Plan) -> bool {
    plan.style.shrink > 0.0 || plan.children.iter().any(bends)
}

/// Whether taffy follows its own rules in a plan, where some sizes are known only at the end.
fn is_fair(plan: &Plan, above: Above) -> bool {
    let style = &plan.style;
    let row = above.style.direction == Axis::Across;
    let is_part = |side| matches!(style.length(side), Length::Part(_));
    let is_set = |side| style.length(side) != Length::Auto;
    let widths = [Side::Width, Side::LeastWidth, Side::MostWidth];
    let along = match row {
        true => [Side::Width, Side::LeastWidth, Side::MostWidth],
        false => [Side::Height, Side::LeastHeight, Side::MostHeight],
    };
    let has_vague_limit = is_part(Side::LeastHeight) || is_part(Side::MostHeight);
    let has_vague_width = !above.known && widths.into_iter().any(is_part);
    let is_over = match (style.length(Side::Height), style.length(Side::MostHeight)) {
        (Length::Points(height), Length::Points(most)) => height > most,
        _ => false,
    };
    let is_uncapped = row && !above.known && is_set(Side::MostWidth) || !row && is_over;
    let is_clamped_early =
        above.bends && !is_set(along[0]) && along[1..].iter().any(|side| is_set(*side));
    let is_rigid = above.bends && row && !matches!(style.length(Side::Width), Length::Points(_));
    let known = match style.length(Side::Width) {
        Length::Auto => above.known && !row && !style.absolute && style.stretches(above.style, 0),
        Length::Points(_) => true,
        Length::Part(_) => above.known,
    };
    let is_padded_wrap = style.wraps && !known && style.pads()[0] > 0.0;
    let is_padded_scroll = above.bends && style.scrolls.is_some() && style.pads() != [0.0; 2];
    let is_vague_scroll = is_padded_scroll || style.scrolls == Some(Axis::Across) && !known;
    let below = Above {
        style,
        known,
        ..above
    };
    !(has_vague_limit || has_vague_width || is_uncapped || is_clamped_early || is_padded_wrap)
        && !(is_rigid && style.shrink == 0.0)
        && !is_vague_scroll
        && plan.children.iter().all(|child| is_fair(child, below))
}

/// Whether taffy made a box its rules do not explain: less than its padding, or past its parent.
fn is_odd(plan: &Plan, places: &mut impl Iterator<Item = [f32; 4]>) -> bool {
    let style = &plan.style;
    let [across, down] = style.pads();
    let [_, _, width, height] = places.next().expect("a place for each");
    let is_cut = width < across + longest(&plan.words) - 0.01 || height < down - 0.01;
    let mut is_odd = is_cut && !style.hidden;
    for child in &plan.children {
        let mut own = places.by_ref().peekable();
        let [x, _, wide, _] = *own.peek().expect("a place for each");
        let sticks_out = match child.style.absolute {
            true => x < -0.01 || x + wide > width + 0.01,
            false => style.direction == Axis::Down && wide > width - across + 0.01,
        };
        is_odd |= sticks_out | is_odd_in(child, &mut own);
    }
    is_odd
}

fn is_odd_in(plan: &Plan, places: &mut dyn Iterator<Item = [f32; 4]>) -> bool {
    is_odd(plan, &mut { places })
}

fn are_near(some: &[[f32; 4]], others: &[[f32; 4]]) -> bool {
    let mut all = some.as_flattened().iter().zip(others.as_flattened());
    all.all(|(a, b)| (a - b).abs() < 0.05)
}

/// Whether taffy, in a plan where it follows its rules, lays the boxes out some other way.
fn differ(plan: &Plan, window: [f32; 2]) -> bool {
    let mut plan = plan.clone();
    plan.style.set(Side::Width, Length::Part(1.0));
    plan.style.set(Side::Height, Length::Part(1.0));
    (plan.style.absolute, plan.style.hidden) = (false, false);
    let above = Above {
        style: &Style::new(Axis::Down),
        known: true,
        bends: bends(&plan),
    };
    if !is_fair(&plan, above) {
        return false;
    }
    let (ours, theirs) = (places(&plan, window), their_places(&plan, window));
    !are_near(&ours, &theirs) && !is_odd(&plan, &mut theirs.into_iter())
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
fn least(mut plan: Plan, fails: impl Fn(&Plan) -> bool) -> Plan {
    while let Some(less) = lesser(&plan).into_iter().find(|less| fails(less)) {
        plan = less;
    }
    plan
}

/// A plan as lines, each box deeper than the one it is in.
fn show(plan: &Plan, depth: usize) -> String {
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

fn count(plan: &Plan) -> usize {
    1 + plan.children.iter().map(count).sum::<usize>()
}

impl Grower {
    fn change(&mut self, plan: &mut Plan, live: &mut Live) {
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
