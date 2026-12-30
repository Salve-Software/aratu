//! Finds what stays the same during a span of time.

use aratu_vector::Affine;

use crate::model::{Movie, Shape};
use crate::stage::{Inside, Node, ROOT, Stage};

// The first and the last time that each clock shows during the span.
#[derive(Clone, Debug)]
pub(crate) struct Span {
    passes: Vec<[f32; 2]>,
}

impl Stage {
    pub(crate) fn span(&self, root: [f32; 2]) -> Span {
        let mut passes = vec![root];
        for clock in &self.clocks[1..] {
            passes.push(clock.passes(&self.movie, passes[clock.outer]));
        }
        Span { passes }
    }
}

impl Span {
    pub(crate) fn of(&self, clock: usize) -> [f32; 2] {
        self.passes[clock]
    }

    fn is_still_in(&self, stage: &Stage, space: usize, within: usize) -> bool {
        let moved = stage.outward(space).take_while(|space| *space != within);
        moved.filter(|space| *space != ROOT).all(|space| {
            let space = &stage.spaces[space];
            space.still.is_some() || {
                let motion = &stage.movie.motions[space.motion];
                motion.is_still(self.of(space.clock))
            }
        })
    }

    // Whether a node looks the same in a coordinate space around it. Its own opacity and visibility do not count.
    pub(crate) fn is_still(&self, stage: &Stage, node: &Node, within: usize) -> bool {
        let passes = self.of(node.clock);
        let masks = node.masks.map(|masks| &stage.movie.masks[masks]);
        let mut masks = masks.into_iter().flatten();
        let are_masks_still = masks.all(|mask| {
            let numbers = [&mask.opacity, &mask.growth];
            mask.outline.is_still(passes) && numbers.iter().all(|own| own.is_still(passes))
        });
        let is_alike =
            |node: &Node| self.is_still(stage, node, within) && self.is_shown_the_same(stage, node);
        are_masks_still
            && self.is_still_in(stage, node.space, within)
            && node
                .matte
                .as_ref()
                .is_none_or(|matte| is_alike(&matte.node))
            && match &node.inside {
                Inside::Shapes(shapes) => stage.movie.are_still(*shapes, passes),
                Inside::Picture(_) => true,
                Inside::Nodes(nodes, _) => nodes.iter().all(is_alike),
            }
    }

    pub(crate) fn is_shown_the_same(&self, stage: &Stage, node: &Node) -> bool {
        let mut shown = node.shown.iter();
        shown.all(|(clock, [from, to])| {
            let [first, last] = self.of(*clock);
            let is_there = *from <= first && last < *to;
            is_there || last < *from || *to <= first
        }) && node.fades.iter().all(|(clock, motion)| {
            let motion = &stage.movie.motions[*motion];
            motion.opacity.is_still(self.of(*clock))
        })
    }

    pub(crate) fn is_ever_there(&self, node: &Node) -> bool {
        node.shown.iter().all(|(clock, [from, to])| {
            let [first, last] = self.of(*clock);
            *from <= last && first < *to
        })
    }

    pub(crate) fn is_opaque(&self, stage: &Stage, node: &Node) -> bool {
        node.fades.iter().all(|(clock, motion)| {
            let passes = self.of(*clock);
            let opacity = &stage.movie.motions[*motion].opacity;
            opacity.is_still(passes) && opacity.value(passes[0]) >= 1.0
        })
    }
}

impl Stage {
    pub(crate) fn still_map(&self, space: usize) -> Option<Affine> {
        let mut around = self.outward(space);
        around.try_fold(Affine::default(), |map, space| {
            Some(self.spaces[space].still?.after(&map))
        })
    }

    pub(crate) fn nearest_that_moves(&self, space: usize) -> usize {
        let mut around = self.outward(space);
        let moving = around.find(|space| self.spaces[*space].still.is_none());
        moving.unwrap_or(ROOT)
    }
}

impl Movie {
    fn are_still(&self, shapes: usize, passes: [f32; 2]) -> bool {
        self.shapes[shapes].iter().all(|shape| match shape {
            Shape::Group(group) => {
                let motion = &self.motions[group.motion];
                motion.is_still(passes)
                    && motion.opacity.is_still(passes)
                    && self.are_still(group.shapes, passes)
            }
            other => other.is_still(passes),
        })
    }
}
