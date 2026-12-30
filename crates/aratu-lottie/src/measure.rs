//! Measures sprites: their bounds, the largest scale at which they show, and the part that is ever visible.

use std::cell::Cell;

use aratu_vector::Point;
use aratu_vector::bounds::{Bounds, contains, intersection, union, wider};

use crate::paint::Painter;
use crate::sprite::{NOTHING, Sprite, area, box_through};
use crate::stage::{Moment, Node, ROOT, Stage};

const MOMENTS: usize = 48;
const MOMENTS_FOR_WHAT_HIDES: usize = 512;
const MOST_FRAMES: usize = 3_000;
const MOST_CORNERS: usize = 20_000_000;
const SLACK: f32 = 0.5;
const SPARE: f32 = 0.1;

// Samples a movie at many moments, up to a limit of work.
pub(crate) struct Lookout {
    corners_left: Cell<usize>,
}

// The view in the coordinate space of a sprite: its bounds over time, and its largest step.
struct Seen {
    all: Bounds,
    last: Option<Bounds>,
    farthest: Point,
}

impl Seen {
    fn add(&mut self, view: Bounds) {
        if let Some(last) = self.last.replace(view) {
            self.farthest = [0, 1].map(|side| {
                let ends = [0, 1].map(|end| (view[end][side] - last[end][side]).abs());
                self.farthest[side].max(ends[0]).max(ends[1])
            });
        }
        self.all = union(self.all, view);
    }

    fn part(&self) -> Option<Bounds> {
        let [low, high] = self.last.map(|_| self.all)?;
        let more = [0, 1].map(|side| self.farthest[side] + (high[side] - low[side]) * SPARE);
        Some(wider([low, high], more))
    }
}

impl Lookout {
    pub(crate) fn new() -> Self {
        Self {
            corners_left: Cell::new(MOST_CORNERS),
        }
    }

    pub(crate) fn has_given_up(&self) -> bool {
        self.corners_left.get() == 0
    }

    fn moments(&self, stage: &Stage, count: usize) -> impl Iterator<Item = Moment> {
        let [from, to] = stage.passes;
        let times = (0..=count).map(move |at| from + (to - from) * at as f32 / count as f32);
        let times = times.take_while(|_| !self.has_given_up());
        times.map(|time| stage.at(time))
    }

    fn painted(
        &self,
        (stage, moment): (&Stage, &Moment),
        bounds_of: impl FnOnce(&mut Painter) -> Option<Bounds>,
    ) -> Option<Bounds> {
        let mut painter = Painter::new(stage, moment, &[]);
        let bounds = bounds_of(&mut painter);
        let left = self.corners_left.get();
        self.corners_left.set(left.saturating_sub(painter.work()));
        bounds
    }

    pub(crate) fn stay_within(
        &self,
        stage: &Stage,
        nodes: &[Node],
        (space, size): (usize, Point),
    ) -> bool {
        self.moments(stage, MOMENTS).all(|moment| {
            let painted = self.painted((stage, &moment), |painter| painter.bounds(nodes, space));
            painted.is_none_or(|painted| contains([[0.0; 2], size], painted, SLACK))
        })
    }

    pub(crate) fn those_ever_seen(&self, stage: &Stage, mut sprites: Vec<Sprite>) -> Vec<Sprite> {
        self.look_at(stage, MOMENTS, sprites.iter_mut().collect());
        let hiding = sprites.iter_mut();
        let hiding = hiding.filter(|sprite| !sprite.is_still && !sprite.is_ever_seen());
        self.look_at(stage, MOMENTS_FOR_WHAT_HIDES, hiding.collect());
        self.cut_to_what_is_seen(stage, &mut sprites);
        sprites.retain(Sprite::is_ever_seen);
        sprites
    }

    fn look_at(&self, stage: &Stage, count: usize, mut sprites: Vec<&mut Sprite>) {
        if sprites.is_empty() {
            return;
        }
        for moment in self.moments(stage, count) {
            for sprite in &mut sprites {
                let map = stage.map(&moment, sprite.space, ROOT);
                let [across, down] = map.stretch();
                sprite.scale = sprite.scale.max(across).max(down);
                let is_known = sprite.is_still && area(sprite.bounds) > 0.0;
                let painted = if is_known {
                    Some(sprite.bounds)
                } else {
                    self.painted((stage, &moment), |painter| painter.bounds_of(sprite))
                };
                if let Some(painted) = painted {
                    sprite.bounds = union(sprite.bounds, painted);
                    sprite.covered = union(sprite.covered, box_through(&map, painted));
                }
            }
        }
    }

    fn cut_to_what_is_seen(&self, stage: &Stage, sprites: &mut [Sprite]) {
        let view = [[0.0; 2], stage.movie.size];
        let mut large = Vec::new();
        for sprite in sprites.iter_mut().filter(|sprite| sprite.is_ever_seen()) {
            let [low, high] = sprite.bounds;
            let comes_in_sight = intersection(sprite.covered, view).is_some();
            if sprite.space == ROOT {
                sprite.bounds = intersection(sprite.bounds, view).unwrap_or(NOTHING);
                sprite.room = view;
            } else if comes_in_sight && sprite.area() <= area(view) {
                sprite.room = wider([low, high], [high[0] - low[0], high[1] - low[1]]);
            } else {
                let (all, last, farthest) = (NOTHING, None, [0.0; 2]);
                large.push((
                    sprite,
                    Seen {
                        all,
                        last,
                        farthest,
                    },
                ));
            }
        }
        if large.is_empty() {
            return;
        }
        let [from, to] = stage.passes;
        let frames = (to - from).ceil() as usize;
        for moment in self.moments(stage, frames.clamp(MOMENTS, MOST_FRAMES)) {
            for (sprite, seen) in &mut large {
                let map = stage.map(&moment, sprite.space, ROOT);
                if let Some(back) = map.inverse() {
                    seen.add(box_through(&back, view));
                }
            }
        }
        for (sprite, seen) in large {
            let part = seen.part().unwrap_or(NOTHING);
            sprite.bounds = intersection(sprite.bounds, part).unwrap_or(NOTHING);
            sprite.room = part;
        }
    }
}
