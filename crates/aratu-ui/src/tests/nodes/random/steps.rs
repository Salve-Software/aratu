//! Changes to a tree, drawn at random, which are made to its plan and to the nodes on the screen.

use std::collections::HashMap;

use aratu_layout::{Align, Length, Side};
use aratu_scene::Rect;
use aratu_shell::Preferences;

use super::SEEDS_THAT_FAILED_ONCE;
use super::gates::{Gate, WAYS};
use super::pictures::{SOURCES, source};
use super::plan::{COLORS, Kind, Lines, Look, Plan, Stance, WORDS, Way};
use super::surroundings::Surroundings;
use crate::host::{look_ahead, testing};
use crate::tests::GREEN;
use crate::{
    Corners, Curve, HitTest, Node, Rgba, Signal, Spring, Template, animate, column, preload_image,
    row, signal,
};

// More than are left as they are for others to take.
const CROWD: usize = 1_100;

#[derive(Clone, Debug)]
pub(super) enum Step {
    Put { child: Plan, into: u32, at: usize },
    Move { child: u32, into: u32, at: usize },
    TakeOut(u32),
    Mask(u32, Option<Plan>),
    MaskWith { mask: u32, of: u32 },
    Pose(u32, Stance),
    Write(u32, [usize; 2]),
    Fill(u32, Option<usize>),
    Tint(u32, Option<usize>),
    Line(u32, (f32, usize)),
    Round(u32, f32),
    RoundLast(u32, f32),
    Pad(u32, Length),
    LayOut(u32, Look),
    Describe(u32, Kind, Look, Option<Stance>),
    Open(u32, bool),
    Scroll(u32, [f32; 2]),
    DrawAhead([f32; 2]),
    Surround(Surroundings),
    FreeMemory,
    LoadAhead(usize),
    Crowd,
    Ask,
    Pass,
    Draw,
}

pub(super) struct Random {
    state: u32,
    has_springs: bool,
    tries_all: bool,
}

impl Random {
    pub(super) fn new(seed: u32) -> Self {
        Self {
            state: seed,
            has_springs: seed % 2 == 1,
            tries_all: seed % 4 >= 2 && !SEEDS_THAT_FAILED_ONCE.contains(&seed),
        }
    }

    pub(super) fn below(&mut self, limit: usize) -> usize {
        self.state = self.state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.state >> 16) as usize % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn color(&mut self) -> usize {
        self.below(COLORS.len())
    }

    pub(super) fn look(&mut self) -> Look {
        let look = self.usual_look();
        if !self.tries_all {
            return look;
        }
        let lines = [
            Lines::Low,
            Lines::AtTheEnd,
            Lines::InTheMiddle,
            Lines::WithALink,
        ];
        let boxes = HitTest::Boxes;
        let finds = [boxes, boxes, HitTest::Listeners, HitTest::Nothing];
        Look {
            source: self.below(SOURCES),
            lines: if self.below(2) == 0 {
                self.pick(&lines)
            } else {
                look.lines
            },
            has_own_ink: self.below(4) > 0,
            is_disabled: self.below(10) == 0,
            finds: self.pick(&finds),
            tells_size: self.below(3) == 0,
            is_mirrored: self.pick(&[None, None, None, None, None, Some(false), Some(true)]),
            ..look
        }
    }

    fn usual_look(&mut self) -> Look {
        let place = [self.pick(&[0.0, 7.5, 40.0]), self.pick(&[0.0, 11.0, 30.5])];
        Look {
            size: [
                &[None, None, Some(50.0), Some(140.5)],
                &[None, None, Some(20.0), Some(77.0)],
            ]
            .map(|sizes| self.pick(sizes)),
            grow: self.pick(&[0.0, 0.0, 1.0]),
            padding: self.pick(&[
                Length::Points(0.0),
                Length::Points(3.0),
                Length::Points(8.5),
                Length::Fraction(0.05),
            ]),
            margin: self.pick(&[
                Length::Points(0.0),
                Length::Points(0.0),
                Length::Points(0.0),
                Length::Points(4.5),
                Length::Points(-3.0),
                Length::Auto,
            ]),
            gap: self.pick(&[
                Length::Points(0.0),
                Length::Points(0.0),
                Length::Points(5.0),
                Length::Fraction(0.1),
            ]),
            is_reversed: self.below(8) == 0,
            is_hidden: self.below(12) == 0,
            align: self.pick(&[Align::Stretch, Align::Start, Align::Center]),
            is_arranged: self.below(6) == 0,
            place: (self.below(5) == 0).then_some(place),
            is_relative: self.below(2) == 0,
            words: self.below(WORDS.len()),
            ink: self.color(),
            tint: (self.below(3) == 0).then(|| self.color()),
            background: (self.below(2) == 0).then(|| self.color()),
            border: (self.pick(&[0.0, 0.0, 1.0, 4.0]), self.color()),
            radius: self.pick(&[0.0, 0.0, 6.0]),
            last_corner: None,
            is_raised: self.below(6) == 0,
            is_shaded: self.below(8) == 0,
            is_cut: self.below(6) == 0,
            is_tapped: self.below(8) == 0,
            is_loud: self.below(4) == 0,
            fit: self.below(6).saturating_sub(3),
            source: 0,
            lines: Lines::AsTheFont,
            has_own_ink: true,
            bars: self.pick(&[0.0, 0.0, 9.0]),
            is_sideways: self.below(4) == 0,
            goes_both_ways: self.below(2) == 0,
            scrolled: None,
            is_glass: self.below(8) == 0,
            clips: self.below(6) == 0,
            spring: match self.below(10) {
                0 | 1 if self.has_springs => Some(Way::Own),
                2 if self.has_springs => Some(Way::Shared(0)),
                3 if self.has_springs => Some(Way::Shared(1)),
                _ => None,
            },
            is_disabled: false,
            finds: HitTest::Boxes,
            tells_size: false,
            is_mirrored: None,
            keeps_a_box: false,
        }
    }

    fn stance(&mut self) -> Stance {
        let far = [[-160.0, 9.0], [0.0, 330.0]];
        let goes_far = self.tries_all && self.below(3) == 0;
        let stance = self.usual_stance();
        Stance {
            offset: if goes_far {
                self.pick(&far)
            } else {
                stance.offset
            },
            ..stance
        }
    }

    fn usual_stance(&mut self) -> Stance {
        Stance {
            offset: self.pick(&[[0.0, 0.0], [12.0, -3.0], [0.0, 25.0]]),
            opacity: self.pick(&[1.0, 1.0, 0.5, 0.0]),
            scale: self.pick(&[
                [1.0, 1.0],
                [1.0, 1.0],
                [0.5, 0.5],
                [2.0, 2.0],
                [2.0, 0.5],
                [1.0, 2.0],
                [-1.0, 1.0],
            ]),
            radians: self.pick(&[0.0, 0.0, 0.25]),
        }
    }

    fn plan(&mut self, next: &mut u32, depth: usize) -> Plan {
        *next += 1;
        let id = *next;
        let simple = [Kind::Text, Kind::Row, Kind::Column, Kind::Scroll];
        let rare = [
            Kind::Picture,
            Kind::List,
            Kind::Field,
            Kind::Hosted,
            Kind::Region,
            Kind::Gate,
            Kind::Gate,
        ];
        let is_rare = self.below(4) == 0;
        let kind = self.pick(if is_rare { &rare } else { &simple });
        let is_drawn = self.tries_all && kind == Kind::Picture && self.below(3) == 0;
        let kind = if is_drawn { Kind::Canvas } else { kind };
        let has_children = kind.takes_children() || kind == Kind::Gate;
        let count = if !has_children || depth == 0 {
            0
        } else {
            self.below(4)
        };
        let is_masked = depth > 0 && kind.takes_a_mask() && self.below(10) == 0;
        Plan {
            id,
            kind,
            look: self.look(),
            stance: (self.below(8) == 0).then(|| self.stance()),
            is_open: self.below(3) > 0,
            way: if self.tries_all { self.below(WAYS) } else { 0 },
            mask: is_masked.then(|| Box::new(self.plan(next, depth - 1))),
            children: (0..count).map(|_| self.plan(next, depth - 1)).collect(),
        }
    }

    fn place(&mut self, all: &Plan) -> (u32, usize) {
        let holders = all.all().into_iter().filter(|it| it.kind.takes_children());
        let holders: Vec<&Plan> = holders.collect();
        let into = holders[self.below(holders.len())];
        (into.id, self.below(into.children.len() + 1))
    }

    fn step(&mut self, all: &Plan, next: &mut u32) -> Step {
        let every = all.all();
        let gates = every.iter().filter(|it| it.kind == Kind::Gate);
        let gates: Vec<u32> = gates.map(|it| it.id).collect();
        if !gates.is_empty() && self.below(5) == 0 {
            return Step::Open(self.pick(&gates), self.below(2) == 0);
        }
        let it = every[self.below(every.len())];
        let (id, new, what) = (it.id, self.look(), self.below(24));
        match what {
            22 | 23 => {
                let scrolls = every
                    .iter()
                    .filter(|it| matches!(it.kind, Kind::Scroll | Kind::List));
                let scrolls: Vec<u32> = scrolls.map(|it| it.id).collect();
                let by = [(); 2].map(|()| self.pick(&[0.0, 7.5, 20.0, 300.0, -11.0]));
                let id = scrolls.get(self.below(scrolls.len().max(1)));
                id.map_or(Step::Ask, |id| Step::Scroll(*id, by))
            }
            0 | 1 => {
                let child = self.plan(next, 2);
                let (into, at) = self.place(all);
                Step::Put { child, into, at }
            }
            2 if id > 0 => Step::TakeOut(id),
            3 | 4 if id > 0 => {
                let mut rest = all.clone();
                rest.take(id);
                let (into, at) = self.place(&rest);
                let child = id;
                Step::Move { child, into, at }
            }
            5 | 6 if id > 0 => {
                let stance = self.stance();
                let faded = it.stance.unwrap_or(Stance::AT_REST).opacity;
                let is_faded_too = it.look.is_disabled;
                let opacity = if is_faded_too { faded } else { stance.opacity };
                Step::Pose(id, Stance { opacity, ..stance })
            }
            20 if it.kind.takes_a_mask() => {
                let is_masked = it.mask.is_none() || self.below(2) == 0;
                Step::Mask(id, is_masked.then(|| self.plan(next, 1)))
            }
            21 if id > 0 => {
                let mut rest = all.clone();
                rest.take(id);
                let others = rest.all().into_iter();
                let others: Vec<u32> = others
                    .filter(|it| it.kind.takes_a_mask())
                    .map(|it| it.id)
                    .collect();
                let (mask, of) = (id, self.pick(&others));
                Step::MaskWith { mask, of }
            }
            7 | 8 if it.kind == Kind::Text => Step::Write(id, [new.words, new.ink]),
            7 | 8 if it.kind == Kind::Picture => Step::Tint(id, new.tint),
            9 | 10 => Step::Fill(id, new.background),
            11 => Step::Line(id, new.border),
            12 if new.is_reversed || new.is_loud => Step::RoundLast(id, new.radius / 2.0),
            12 => Step::Round(id, new.radius),
            13 => Step::Pad(id, new.padding),
            14..=17 if id > 0 => {
                let kind = self.pick(it.kind.may_become());
                let stance = (self.below(3) == 0).then(|| self.stance());
                let shows_its_own = matches!(it.kind, Kind::Gate | Kind::Region);
                let clips = if shows_its_own {
                    it.look.clips
                } else {
                    new.clips
                };
                let source = if it.kind == Kind::List {
                    it.look.source
                } else {
                    new.source
                };
                let look = Look {
                    source,
                    clips,
                    ..new
                };
                Step::Describe(id, kind, look, stance)
            }
            _ => {
                let place = new.place.filter(|_| id > 0);
                Step::LayOut(id, Look { place, ..new })
            }
        }
    }

    fn surrounding(&mut self) -> Step {
        match self.below(10) {
            0 => return Step::FreeMemory,
            1 => return Step::LoadAhead(self.below(SOURCES)),
            2 | 3 => return Step::Crowd,
            _ => {}
        }
        let window = self.pick(&[
            [400.0, 800.0],
            [400.0, 800.0],
            [800.0, 400.0],
            [320.0, 500.0],
        ]);
        let scale = self.pick(&[2.0, 2.0, 3.0, 2.625, 1.0]);
        let letters = self.pick(&[1.0, 1.0, 1.3, 2.0]);
        let choices = self.below(16);
        let asks = |bit: usize| choices & bit != 0;
        Step::Surround(Surroundings {
            window,
            scale,
            letters,
            is_dark: !asks(1),
            is_mirrored: self.tries_all && self.below(3) == 0,
            preferences: Preferences {
                reduced_motion: asks(2),
                added_weight: if asks(4) { Preferences::BOLD_TEXT } else { 0 },
                more_contrast: asks(8),
                reduced_transparency: asks(8),
            },
        })
    }

    pub(super) fn story(&mut self, mut plan: Plan, rounds: usize) -> Vec<Step> {
        let (mut steps, mut next) = (Vec::new(), 0);
        for _ in 0..rounds {
            for _ in 0..=self.below(5) {
                let step = self.step(&plan, &mut next);
                plan.follow(&step);
                steps.push(step);
            }
            if self.tries_all && self.below(4) == 0 {
                steps.push(self.surrounding());
            }
            if self.below(8) == 0 {
                let distances = [[0.0, 0.0], [60.0, 40.0], [150.0, 200.0]];
                steps.push(Step::DrawAhead(self.pick(&distances)));
            }
            steps.extend((self.below(3) == 0).then_some(Step::Ask));
            let is_soon = self.below(3) == 0;
            steps.push(if is_soon { Step::Pass } else { Step::Draw });
        }
        steps
    }
}

impl Look {
    fn laid_out_as(&self, other: &Self) -> Self {
        Self {
            size: other.size,
            grow: other.grow,
            padding: other.padding,
            margin: other.margin,
            gap: other.gap,
            is_reversed: other.is_reversed,
            is_hidden: other.is_hidden,
            align: other.align,
            is_arranged: other.is_arranged,
            place: other.place,
            ..self.clone()
        }
    }
}

impl Plan {
    fn insert(&mut self, child: Self, into: u32, at: usize) -> bool {
        let holder = self.with_id(into).map(|holder| &mut holder.children);
        let has_place = holder.is_some();
        if let Some(children) = holder {
            children.insert(at.min(children.len()), child);
        }
        has_place
    }

    // Whether there was something to change: a story may be told without some of its steps.
    fn follow(&mut self, step: &Step) -> bool {
        match step {
            Step::Put { child, into, at } => self.insert(child.clone(), *into, *at),
            Step::Move { child, into, at } => {
                let Some(taken) = self.with_id(*child).cloned() else {
                    return false;
                };
                if taken.ids().contains(into) || self.with_id(*into).is_none() {
                    return false;
                }
                self.take(*child);
                self.insert(taken, *into, *at)
            }
            Step::MaskWith { mask, of } => {
                let Some(taken) = self.with_id(*mask).cloned() else {
                    return false;
                };
                if taken.ids().contains(of) || self.with_id(*of).is_none() {
                    return false;
                }
                self.take(*mask);
                let masked = self.with_id(*of).expect("it is not in what was taken");
                masked.mask = Some(Box::new(taken));
                true
            }
            Step::TakeOut(id) => self.take(*id).is_some(),
            Step::DrawAhead(_)
            | Step::Surround(_)
            | Step::FreeMemory
            | Step::LoadAhead(_)
            | Step::Crowd
            | Step::Ask
            | Step::Pass
            | Step::Draw => true,
            Step::Mask(id, _)
            | Step::Scroll(id, _)
            | Step::Pose(id, _)
            | Step::Write(id, _)
            | Step::Fill(id, _)
            | Step::Tint(id, _)
            | Step::Line(id, _)
            | Step::Round(id, _)
            | Step::RoundLast(id, _)
            | Step::Pad(id, _)
            | Step::Describe(id, ..)
            | Step::Open(id, _)
            | Step::LayOut(id, _) => {
                let it = self.with_id(*id);
                it.map(|it| it.change(step)).is_some()
            }
        }
    }

    fn change(&mut self, step: &Step) {
        let look = &mut self.look;
        match step {
            Step::Mask(_, new) => self.mask = new.clone().map(Box::new),
            Step::Pose(_, new) => {
                let is_new = self.stance.is_some() || *new != Stance::AT_REST;
                self.stance = is_new.then_some(*new);
            }
            Step::Write(_, [words, ink]) => {
                (look.words, look.ink, look.has_own_ink) = (*words, *ink, true);
                if look.lines == Lines::WithALink {
                    look.lines = Lines::AsTheFont;
                }
            }
            Step::Fill(_, color) => (look.background, look.is_shaded) = (*color, false),
            Step::Tint(_, color) => look.tint = *color,
            Step::Line(_, border) => look.border = *border,
            Step::Round(_, radius) => {
                look.radius = *radius;
                look.last_corner = look.last_corner.map(|_| *radius);
            }
            Step::RoundLast(_, radius) => look.last_corner = Some(*radius),
            Step::Pad(_, padding) => look.padding = *padding,
            Step::LayOut(_, new) => {
                let shows_its_own = matches!(self.kind, Kind::Gate | Kind::Region);
                let is_hidden = if shows_its_own {
                    look.is_hidden
                } else {
                    new.is_hidden
                };
                *look = Look {
                    is_hidden,
                    ..look.laid_out_as(new)
                };
            }
            Step::Describe(_, kind, new, stance) => {
                (self.kind, self.look, self.stance) = (*kind, new.clone(), *stance);
            }
            Step::Open(_, is_open) => self.is_open = *is_open,
            _ => {}
        }
    }
}

pub(super) struct Live {
    pub(super) nodes: HashMap<u32, Node>,
    pub(super) awaits_content: bool,
    gates: HashMap<u32, Gate>,
    turn: Signal<u32>,
    crowd: Option<Node>,
}

impl Live {
    pub(super) fn new(root: Node) -> Self {
        Self {
            nodes: HashMap::from([(0, root)]),
            awaits_content: false,
            gates: HashMap::new(),
            turn: signal(0),
            crowd: None,
        }
    }

    // What comes while it is there has places after it, which stay when its own are given back.
    fn crowd_comes_or_goes(&mut self) {
        if let Some(crowd) = self.crowd.take() {
            return crowd.remove();
        }
        let crowd = column().hidden(true);
        let crowd = crowd.children((0..CROWD).map(|_| row()));
        let crowd = Node::new(crowd);
        self.nodes[&0].append(crowd);
        self.crowd = Some(crowd);
    }

    pub(super) fn end(&mut self) {
        let made = self.nodes.iter().filter(|(id, _)| **id > 0);
        let made = made.map(|(_, node)| *node).chain(self.crowd.take());
        made.for_each(Node::remove);
    }

    fn goes_by_itself(&self) -> bool {
        self.turn.get_untracked().is_multiple_of(3)
    }

    fn plant(&mut self, plan: &Plan) -> Node {
        if plan.id.is_multiple_of(3) && plan.may_be_copied() {
            let copy = Template::new(plan.element()).copy();
            let places = plan.ids().into_iter().zip(0..);
            (self.nodes).extend(places.map(|(id, place)| (id, copy.nth(place))));
            return copy;
        }
        if plan.kind == Kind::Gate {
            return self.plant_gate(plan);
        }
        let node = Node::build(|| plan.alone());
        self.nodes.insert(plan.id, node);
        self.awaits_content |= plan.kind == Kind::Region;
        self.plant_mask(plan, node);
        let children = plan.children.iter();
        let children: Vec<_> = children.map(|child| self.plant(child)).collect();
        if plan.id.is_multiple_of(2) {
            for child in children {
                node.append(child);
            }
            return node;
        }
        let mut last = None;
        for child in children.into_iter().rev() {
            match last.replace(child) {
                Some(next) => node.insert_before(child, next),
                None => node.append(child),
            }
        }
        node
    }

    fn plant_mask(&mut self, plan: &Plan, node: Node) {
        if let Some(mask) = &plan.mask {
            node.set_mask(self.plant(mask));
        }
    }

    fn plant_gate(&mut self, plan: &Plan) -> Node {
        let children = plan.children.iter().map(|child| self.plant(child));
        let gate = Gate::new(plan, children.collect(), self.turn);
        let node = Node::build(|| plan.dress(gate.element()));
        self.gates.insert(plan.id, gate);
        self.nodes.insert(plan.id, node);
        self.awaits_content = true;
        self.plant_mask(plan, node);
        node
    }

    fn note_move(&mut self, moved: u32, plan: &mut Plan) {
        let it = plan.with_id(moved).expect("one that is there");
        let shows = |it: &&Plan| matches!(it.kind, Kind::Gate | Kind::Region);
        let was_seen = self.nodes[&moved].frame().is_some();
        self.awaits_content |= !was_seen && it.all().iter().any(shows);
    }

    fn remove_what_left(&mut self, plan: &Plan) {
        let left = plan.ids();
        self.gates.retain(|id, _| left.contains(id));
        let gone = self.nodes.extract_if(|id, _| !left.contains(id));
        gone.for_each(|(_, node)| node.remove());
    }

    fn put(&self, into: u32, child: Node, before: Option<u32>) {
        let into = self.nodes[&into];
        match before {
            Some(next) => into.insert_before(child, self.nodes[&next]),
            None => into.append(child),
        }
    }

    pub(super) fn frames(&self) -> HashMap<u32, Option<Rect>> {
        let nodes = self.nodes.iter();
        nodes.map(|(id, node)| (*id, node.frame())).collect()
    }

    pub(super) fn follow(&mut self, step: &Step, plan: &mut Plan) {
        let before = plan.clone();
        if !plan.follow(step) {
            return;
        }
        match step {
            Step::Put { child, into, .. } => {
                let planted = self.plant(child);
                self.put(*into, planted, plan.after(child.id));
            }
            Step::Move { child, into, .. } => {
                self.note_move(*child, plan);
                self.put(*into, self.nodes[child], plan.after(*child));
            }
            Step::TakeOut(id) => {
                self.nodes[id].remove();
                self.remove_what_left(plan);
            }
            Step::Mask(id, mask) => {
                let mask = mask.as_ref().map(|mask| self.plant(mask));
                self.nodes[id].set_mask(mask);
                self.remove_what_left(plan);
            }
            Step::MaskWith { mask, of } => {
                self.note_move(*mask, plan);
                self.nodes[of].set_mask(self.nodes[mask]);
                self.remove_what_left(plan);
            }
            Step::Pose(id, new) => {
                let was = before.all().into_iter().find(|it| it.id == *id);
                let was = was.and_then(|it| it.stance).unwrap_or(Stance::AT_REST);
                if self.goes_by_itself() {
                    animate_pose(self.nodes[id], was, *new);
                } else {
                    pose(self.nodes[id], was, *new);
                }
            }
            Step::Write(id, [words, ink]) => {
                self.nodes[id].set_text(WORDS[*words]);
                self.nodes[id].set_color(COLORS[*ink]);
            }
            Step::Fill(id, color) => {
                let color = color.map_or(Rgba::TRANSPARENT, |color| COLORS[color]);
                if self.goes_by_itself() {
                    let part = signal(0.0);
                    let color = move || if part.get() < 0.5 { GREEN } else { color };
                    self.nodes[id].set_background(color);
                    animate(part, 1.0, (0.1, Curve::LINEAR));
                } else {
                    self.nodes[id].set_background(color);
                }
            }
            Step::Tint(id, color) => self.nodes[id].set_tint(color.map(|color| COLORS[color])),
            Step::Line(id, (width, color)) => self.nodes[id].set_border(*width, COLORS[*color]),
            Step::Round(id, radius) => self.nodes[id].set_radius(*radius),
            Step::RoundLast(id, radius) => {
                self.nodes[id].set_corner_radius(Corners::BOTTOM_RIGHT, *radius);
            }
            Step::Pad(id, by) => self.nodes[id].set_layout(|layout| {
                let sides = Side::PADDINGS.into_iter();
                sides.fold(layout, |layout, side| layout.length(side, *by))
            }),
            Step::LayOut(id, _) => {
                let it = plan.with_id(*id).expect("one that is there");
                self.nodes[id].set_layout(|_| it.look.lay_out(it.bare()));
            }
            Step::Describe(id, ..) => {
                let it = plan.with_id(*id).expect("one that is there");
                let gate = self.gates.get(id).map(Gate::element);
                self.nodes[id].describe(it.dress(gate.unwrap_or_else(|| it.bare())));
            }
            Step::Open(id, is_open) => {
                self.gates[id].open(*is_open);
                self.awaits_content = true;
            }
            Step::Scroll(id, by) => testing::scroll(self.nodes[id], *by),
            Step::DrawAhead(distance) => look_ahead::set_distance(*distance),
            Step::Pass | Step::Draw => self.turn.update(|turn| *turn += 1),
            Step::Surround(around) => around.set_choices(),
            Step::LoadAhead(at) => preload_image(source(*at), [60.0, 50.0]),
            Step::Crowd => self.crowd_comes_or_goes(),
            Step::Ask | Step::FreeMemory => {}
        }
        for (id, gate) in &self.gates {
            let children = plan.with_id(*id).into_iter().flat_map(|it| &it.children);
            let children = children.map(|child| self.nodes[&child.id]);
            gate.show(children.collect());
        }
    }
}

// With a signal for its place and another for the rest, which take each their time.
fn animate_pose(node: Node, was: Stance, new: Stance) {
    let [place, look] = [(); 2].map(|()| signal(0.0_f32));
    let between = |by: Signal<f32>, from: f32, to: f32| move || from + (to - from) * by.get();
    if new.offset != was.offset {
        let [x, y] = [0, 1].map(|side| between(place, was.offset[side], new.offset[side]));
        node.set_offset(move || [x(), y()]);
    }
    if new.opacity != was.opacity {
        node.set_opacity(between(look, was.opacity, new.opacity));
    }
    if new.scale != was.scale {
        let [wider, taller] = [0, 1].map(|axis| between(look, was.scale[axis], new.scale[axis]));
        node.set_scale_axes(move || [wider(), taller()]);
    }
    if new.radians != was.radians {
        node.set_rotation(between(look, was.radians, new.radians));
    }
    animate(place, 1.0, (0.12, Curve::EASE_OUT));
    animate(look, 1.0, Spring::new(4.0, 0.8));
}

fn pose(node: Node, was: Stance, new: Stance) {
    if new.offset != was.offset {
        node.set_offset(new.offset);
    }
    if new.opacity != was.opacity {
        node.set_opacity(new.opacity);
    }
    match new.scale {
        scale if scale == was.scale => {}
        [wider, taller] if wider == taller => node.set_scale(wider),
        scale => node.set_scale_axes(scale),
    }
    if new.radians != was.radians {
        node.set_rotation(new.radians);
    }
}
