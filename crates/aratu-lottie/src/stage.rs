//! The tree of layers that is played. Each has a coordinate space and a clock, and a composition that is shown
//! twice is in the tree twice.

use std::sync::Arc;

use aratu_vector::bounds::Bounds;
use aratu_vector::{Affine, Point};

use crate::model::{Content, Group, Layer, Movie, NameId, Nested, Shape};
use crate::sprite::Veil;
use crate::ways::Rule;

// The coordinate space of the movie, and the clock of its timeline.
pub(crate) const ROOT: usize = 0;
const ALWAYS: [f32; 2] = [f32::MIN, f32::MAX];
const MOMENT: f32 = 0.01;

#[derive(Debug)]
pub(crate) struct Stage {
    pub(crate) movie: Arc<Movie>,
    pub(crate) spaces: Vec<Space>,
    pub(crate) clocks: Vec<Clock>,
    pub(crate) passes: [f32; 2],
    rules: Vec<Rule>,
}

#[derive(Clone, Debug)]
pub(crate) struct Space {
    parent: usize,
    pub(crate) motion: usize,
    pub(crate) clock: usize,
    pub(crate) still: Option<Affine>,
}

#[derive(Clone, Debug)]
pub(crate) struct Clock {
    pub(crate) outer: usize,
    start: f32,
    stretch: f32,
    remap: Option<usize>,
    end: f32,
}

// A layer, or a group of shapes with a transform of its own. The first of the nodes inside is at the back. Each
// of its styles has a rule, in their order, if there are any.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) space: usize,
    pub(crate) clock: usize,
    pub(crate) shown: Vec<(usize, [f32; 2])>,
    pub(crate) fades: Vec<(usize, usize)>,
    pub(crate) masks: Option<usize>,
    pub(crate) matte: Option<Box<MatteNode>>,
    pub(crate) cut: Option<Bounds>,
    pub(crate) named: Named,
    pub(crate) rules: Vec<Option<usize>>,
    pub(crate) inside: Inside,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Named {
    way: Vec<NameId>,
    rule: Option<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct MatteNode {
    pub(crate) node: Node,
    pub(crate) is_by_light: bool,
    pub(crate) is_inverted: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Inside {
    Shapes(usize),
    Picture(usize),
    Nodes(Vec<Node>, Point),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Moment {
    pub(crate) times: Vec<f32>,
    maps: Vec<Affine>,
}

struct Spot {
    space: usize,
    clock: usize,
    named: Named,
}

impl Clock {
    fn sent_to(&self, time: f32) -> f32 {
        let is_the_end = (time - self.end).abs() < MOMENT;
        let last_moment = self.end - MOMENT;
        if is_the_end { last_moment } else { time }
    }

    pub(crate) fn passes(&self, movie: &Movie, around: [f32; 2]) -> [f32; 2] {
        match self.remap.map(|remap| &movie.remaps[remap]) {
            Some(remap) if remap.is_still(around) => [self.sent_to(remap.value(around[0])); 2],
            Some(_) => ALWAYS,
            None => {
                let [one, other] = around.map(|time| (time - self.start) / self.stretch);
                [one.min(other), one.max(other)]
            }
        }
    }
}

impl Stage {
    pub(crate) fn new(movie: Arc<Movie>, passes: [f32; 2], rules: Vec<Rule>) -> (Self, Vec<Node>) {
        let root = Space {
            parent: ROOT,
            motion: 0,
            clock: ROOT,
            still: Some(Affine::default()),
        };
        let clock = Clock {
            outer: ROOT,
            start: 0.0,
            stretch: 1.0,
            remap: None,
            end: f32::MAX,
        };
        let mut stage = Self {
            movie: Arc::clone(&movie),
            spaces: vec![root],
            clocks: vec![clock],
            passes,
            rules,
        };
        let spot = Spot {
            space: ROOT,
            clock: ROOT,
            named: Named::default(),
        };
        let nodes = stage.nodes(&movie, &movie.layers, &spot);
        (stage, nodes)
    }

    fn nodes(&mut self, movie: &Movie, layers: &[Layer], around: &Spot) -> Vec<Node> {
        let first = self.spaces.len();
        for layer in layers {
            let parent = layer.parent.map_or(around.space, |parent| first + parent);
            self.add_space(parent, layer.motion, around.clock);
        }
        let shown = layers.iter().enumerate().rev();
        let shown = shown.filter(|(_, layer)| !layer.is_hidden && !layer.is_only_a_matte);
        shown
            .map(|(at, _)| self.node(movie, layers, (at, first), around))
            .collect()
    }

    fn node(
        &mut self,
        movie: &Movie,
        layers: &[Layer],
        (at, first): (usize, usize),
        around: &Spot,
    ) -> Node {
        let layer = &layers[at];
        let named = self.named(layer.name, &around.named);
        let space = first + at;
        let inside = match layer.content {
            Content::Nothing => Inside::Nodes(Vec::new(), [0.0; 2]),
            Content::Shapes(shapes) => Inside::Shapes(shapes),
            Content::Picture(picture) => Inside::Picture(picture),
            Content::Layers(nested) => {
                let clock = self.add_clock(around.clock, nested);
                let named = named.clone();
                let spot = Spot {
                    space,
                    clock,
                    named,
                };
                let nodes = self.nodes(movie, &movie.comps[nested.comp], &spot);
                Inside::Nodes(nodes, nested.size)
            }
        };
        let matte = layer.matte.map(|matte| {
            Box::new(MatteNode {
                node: self.node(movie, layers, (matte.layer, first), around),
                is_by_light: matte.is_by_light,
                is_inverted: matte.is_inverted,
            })
        });
        Node {
            space,
            clock: around.clock,
            shown: vec![(around.clock, layer.frames)],
            fades: vec![(around.clock, layer.motion)],
            masks: layer.masks,
            matte,
            cut: None,
            rules: self.rules_in(&inside, &named),
            named,
            inside,
        }
    }

    pub(crate) fn node_of_group(&mut self, layer: &Node, group: &Group) -> Node {
        let inside = Inside::Shapes(group.shapes);
        let named = self.named(group.name, &layer.named);
        Node {
            space: self.add_space(layer.space, group.motion, layer.clock),
            clock: layer.clock,
            shown: layer.shown.clone(),
            fades: vec![(layer.clock, group.motion)],
            masks: None,
            matte: None,
            cut: layer.cut,
            rules: self.rules_in(&inside, &named),
            named,
            inside,
        }
    }

    fn rule_for(&self, way: &[NameId]) -> Option<usize> {
        self.rules
            .iter()
            .rposition(|rule| rule.is_for(way, &self.movie))
    }

    fn named(&self, name: NameId, around: &Named) -> Named {
        if self.rules.is_empty() {
            return Named::default();
        }
        let way = [&around.way[..], &[name]].concat();
        let rule = self.rule_for(&way).or(around.rule);
        Named { way, rule }
    }

    fn rules_in(&self, inside: &Inside, named: &Named) -> Vec<Option<usize>> {
        let mut rules = Vec::new();
        if let (Inside::Shapes(shapes), false) = (inside, self.rules.is_empty()) {
            let mut way = named.way.clone();
            self.add_rules_of(*shapes, (&mut way, named.rule), &mut rules);
        }
        rules
    }

    fn add_rules_of(
        &self,
        shapes: usize,
        (way, around): (&mut Vec<NameId>, Option<usize>),
        rules: &mut Vec<Option<usize>>,
    ) {
        for shape in &self.movie.shapes[shapes] {
            match shape {
                Shape::Group(group) => {
                    way.push(group.name);
                    let rule = self.rule_for(way).or(around);
                    self.add_rules_of(group.shapes, (way, rule), rules);
                    way.pop();
                }
                Shape::Style(style) => {
                    let own = style.names.map(|name| {
                        way.push(name);
                        let rule = self.rule_for(way);
                        way.pop();
                        rule
                    });
                    rules.push(own[0].max(own[1]).or(around));
                }
                _ => {}
            }
        }
    }

    fn add_space(&mut self, parent: usize, motion: usize, clock: usize) -> usize {
        let passes = self.span(self.passes).of(clock);
        let own = &self.movie.motions[motion];
        self.spaces.push(Space {
            parent,
            motion,
            clock,
            still: own.is_still(passes).then(|| own.map(passes[0])),
        });
        self.spaces.len() - 1
    }

    fn add_clock(&mut self, outer: usize, nested: Nested) -> usize {
        let ends = self.movie.comps[nested.comp].iter();
        let ends = ends.map(|layer| layer.frames[1]);
        self.clocks.push(Clock {
            end: ends.fold(f32::MIN, f32::max),
            outer,
            start: nested.start,
            stretch: nested.stretch,
            remap: nested.remap,
        });
        self.clocks.len() - 1
    }

    pub(crate) fn go_to(&self, time: f32, moment: &mut Moment) {
        moment.times.clear();
        moment.times.push(time);
        for clock in &self.clocks[1..] {
            let around = moment.times[clock.outer];
            moment.times.push(match clock.remap {
                Some(remap) => clock.sent_to(self.movie.remaps[remap].value(around)),
                None => (around - clock.start) / clock.stretch,
            });
        }
        let Moment { times, maps } = moment;
        maps.clear();
        maps.extend(self.spaces.iter().map(|space| {
            let moving = || self.movie.motions[space.motion].map(times[space.clock]);
            space.still.unwrap_or_else(moving)
        }));
    }

    pub(crate) fn at(&self, time: f32) -> Moment {
        let mut moment = Moment::default();
        self.go_to(time, &mut moment);
        moment
    }

    pub(crate) fn opacity(&self, moment: &Moment, veil: Option<&Veil>) -> f32 {
        veil.map_or(1.0, |veil| self.product(moment, &veil.shown, &veil.fades))
    }

    pub(crate) fn product(
        &self,
        moment: &Moment,
        shown: &[(usize, [f32; 2])],
        fades: &[(usize, usize)],
    ) -> f32 {
        let is_there = shown.iter().all(|(clock, [from, to])| {
            let time = moment.times[*clock];
            *from <= time && time < *to
        });
        if !is_there {
            return 0.0;
        }
        let opacities = fades.iter().map(|(clock, motion)| {
            let opacity = &self.movie.motions[*motion].opacity;
            opacity.value(moment.times[*clock])
        });
        opacities.product()
    }

    pub(crate) fn outward(&self, space: usize) -> impl Iterator<Item = usize> {
        let around = |space: &usize| (*space != ROOT).then(|| self.spaces[*space].parent);
        std::iter::successors(Some(space), around)
    }

    pub(crate) fn map(&self, moment: &Moment, space: usize, within: usize) -> Affine {
        let around = self.outward(space).take_while(|space| *space != within);
        around.fold(Affine::default(), |map, space| {
            moment.maps[space].after(&map)
        })
    }
}
