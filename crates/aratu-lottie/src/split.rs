//! Splits a movie into sprites. One that keeps its shape is painted once, and only moved and faded. One that
//! changes is painted again, separately from the others.

use aratu_vector::Point;
use aratu_vector::bounds::{Bounds, contains, intersection, union};

use crate::measure::Lookout;
use crate::model::Shape;
use crate::span::Span;
use crate::sprite::{Sprite, area};
use crate::stage::{Inside, Node, Stage};

const SLACK: f32 = 0.5;
const MOST_SPRITES: usize = 64;
const MOST_VIEWS_OF_PIXELS: f32 = 4.0;
const WASTED_BY_A_MERGE: f32 = 0.05;

struct Splitter<'s> {
    stage: &'s mut Stage,
    span: Span,
    view: Bounds,
    sprites: Vec<Sprite>,
    lookout: Lookout,
}

pub(crate) fn split(stage: &mut Stage, nodes: Vec<Node>) -> Vec<Sprite> {
    let whole = nodes.clone();
    let mut splitter = Splitter {
        span: stage.span(stage.passes),
        view: [[0.0; 2], stage.movie.size],
        stage,
        sprites: Vec::new(),
        lookout: Lookout::new(),
    };
    for node in nodes {
        splitter.take_apart(node, None);
    }
    let sprites = std::mem::take(&mut splitter.sprites);
    splitter.sprites = splitter.lookout.those_ever_seen(splitter.stage, sprites);
    if splitter.lookout.has_given_up() {
        let view = splitter.view;
        return vec![Sprite::painted_in_place(whole, (view, None), view)];
    }
    splitter.merge_neighbors();
    splitter.keep_within_limits();
    splitter.sprites
}

impl Splitter<'_> {
    fn take_apart(&mut self, mut node: Node, clip: Option<Bounds>) {
        if !self.span.is_ever_there(&node) {
            return;
        }
        let is_plain = node.masks.is_none() && node.matte.is_none();
        let is_opaque = self.span.is_opaque(self.stage, &node);
        match node.inside {
            Inside::Nodes(ref mut nodes, size) if is_plain && (is_opaque || nodes.len() == 1) => {
                let nodes = std::mem::take(nodes);
                match self.cut_of(&nodes, (node.space, size), clip) {
                    Some(clip) => {
                        for mut inner in nodes {
                            inner.shown.extend(&node.shown);
                            if !is_opaque {
                                inner.fades.extend(&node.fades);
                            }
                            self.take_apart(inner, clip);
                        }
                    }
                    None => self.add(
                        Node {
                            inside: Inside::Nodes(nodes, size),
                            ..node
                        },
                        clip,
                    ),
                }
            }
            Inside::Shapes(shapes) if is_plain && self.has_only_groups(shapes, is_opaque) => {
                let movie = std::sync::Arc::clone(&self.stage.movie);
                for shape in movie.shapes[shapes].iter().rev() {
                    let Shape::Group(group) = shape else { continue };
                    let mut inner = self.stage.node_of_group(&node, group);
                    if !is_opaque {
                        inner.fades.extend(&node.fades);
                    }
                    self.take_apart(inner, clip);
                }
            }
            _ => self.add(node, clip),
        }
    }

    fn has_only_groups(&self, shapes: usize, is_opaque: bool) -> bool {
        let shapes = &self.stage.movie.shapes[shapes];
        let are_groups = shapes.iter().all(|shape| matches!(shape, Shape::Group(_)));
        are_groups && (is_opaque || shapes.len() == 1)
    }

    // The clip for the layers of a composition once they are separate: `Some(None)` if they stay inside of it,
    // and `None` if it moves or is rotated, so that no upright box can clip them.
    fn cut_of(
        &self,
        nodes: &[Node],
        (space, size): (usize, Point),
        clip: Option<Bounds>,
    ) -> Option<Option<Bounds>> {
        let still = self.stage.still_map(space).filter(|map| {
            let [_, b, c, _, ..] = map.0;
            b == 0.0 && c == 0.0
        });
        let shown = still.map(|map| {
            let [one, other] = [map.apply([0.0; 2]), map.apply(size)];
            [
                [0, 1].map(|side| one[side].min(other[side])),
                [0, 1].map(|side| one[side].max(other[side])),
            ]
        });
        let shows_the_view = shown.is_some_and(|shown| contains(shown, self.view, SLACK));
        if shows_the_view || self.lookout.stay_within(self.stage, nodes, (space, size)) {
            return Some(clip);
        }
        let shown = shown?;
        Some(Some(clip.map_or(shown, |clip| {
            intersection(clip, shown).unwrap_or([shown[0]; 2])
        })))
    }

    fn add(&mut self, node: Node, clip: Option<Bounds>) {
        let space = self.stage.nearest_that_moves(node.space);
        let is_still = self.span.is_still(self.stage, &node, space);
        let has_a_veil = !self.span.is_shown_the_same(self.stage, &node);
        let sprite = Sprite::new(node, (space, clip), is_still);
        self.sprites
            .push(if has_a_veil { sprite.veiled() } else { sprite });
    }

    fn merge_neighbors(&mut self) {
        let whole = area(self.view);
        let mut merged: Vec<Sprite> = Vec::with_capacity(self.sprites.len());
        for sprite in std::mem::take(&mut self.sprites) {
            let is_worth_it = |last: &Sprite| {
                let together = area(union(last.bounds, sprite.bounds));
                let scale = last.scale.max(sprite.scale);
                let apart = last.area() + sprite.area();
                together * scale * scale <= 2.0 * apart + WASTED_BY_A_MERGE * whole
            };
            let last = merged.last_mut().filter(|last| last.goes_with(&sprite));
            match last.filter(|last| is_worth_it(last)) {
                Some(last) => last.absorb(sprite),
                None => merged.push(sprite),
            }
        }
        self.sprites = merged;
    }

    fn keep_within_limits(&mut self) {
        while self.sprites.len() > MOST_SPRITES {
            let pairs = self.sprites.windows(2).enumerate();
            let sizes = pairs.map(|(at, pair)| (at, area(union(pair[0].covered, pair[1].covered))));
            let Some((at, _)) = sizes.min_by(|(_, one), (_, other)| one.total_cmp(other)) else {
                break;
            };
            self.paint_in_place(at..at + 2);
        }
        let most = MOST_VIEWS_OF_PIXELS * area(self.view);
        while self.sprites.iter().map(Sprite::area).sum::<f32>() > most {
            let moving = self.sprites.iter().enumerate();
            let moving = moving.filter(|(_, sprite)| !sprite.is_painted_in_place());
            let largest = moving.max_by(|(_, one), (_, other)| one.area().total_cmp(&other.area()));
            match largest.map(|(at, _)| at) {
                Some(at) => self.paint_in_place(at..at + 1),
                None => return self.paint_in_place(0..self.sprites.len()),
            }
        }
    }

    fn paint_in_place(&mut self, mut range: std::ops::Range<usize>) {
        let is_in_place = |at: usize| {
            let sprite = self.sprites.get(at);
            sprite.is_some_and(Sprite::is_painted_in_place)
        };
        if range.start > 0 && is_in_place(range.start - 1) {
            range.start -= 1;
        }
        if is_in_place(range.end) {
            range.end += 1;
        }
        let at = range.start;
        let taken: Vec<_> = self.sprites.drain(range).collect();
        let covered = taken.iter().map(|sprite| sprite.covered).reduce(union);
        let covered = covered.and_then(|covered| intersection(covered, self.view));
        let clip = taken[0].clip;
        let has_one_clip = taken.iter().all(|sprite| sprite.clip == clip);
        let nodes = taken.into_iter().flat_map(|sprite| {
            let own = sprite.clip.filter(|_| !has_one_clip);
            sprite.nodes.into_iter().map(move |node| Node {
                cut: own.or(node.cut),
                ..node
            })
        });
        let nodes = nodes.collect();
        if let Some(covered) = covered {
            let clip = clip.filter(|_| has_one_clip);
            let sprite = Sprite::painted_in_place(nodes, (covered, clip), self.view);
            self.sprites.insert(at, sprite);
        }
    }
}
