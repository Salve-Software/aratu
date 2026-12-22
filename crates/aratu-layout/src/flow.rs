//! The two walks that lay a tree out: sizes asked from the content up, places given from the top.

mod baselines;
pub(crate) mod lines;
mod placing;
mod sizes;

use crate::style::{Axis, LEAST, MOST, SIZE, Style};
use crate::tree::{Answers, Node};
use lines::{Item, Line};

const ACROSS: usize = Axis::Across as usize;
const DOWN: usize = Axis::Down as usize;

/// How much room there is for a box across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    Least,
    Most,
    Within(f32),
}

/// Measures the boxes that have content, without the padding they have around it.
pub trait Contents {
    fn width(&mut self, node: usize, room: Room) -> f32;
    fn height(&mut self, node: usize, width: f32) -> f32;
    fn baseline(&mut self, node: usize, width: f32) -> f32;
}

pub(crate) struct Flow<'a, C> {
    pub nodes: &'a mut [Node],
    pub styles: &'a [Style],
    pub items: &'a mut Vec<Item>,
    pub lines: &'a mut Vec<Line>,
    pub contents: &'a mut C,
}

/// Holds a size to its limits, where NaN is a limit or a size that is not known.
fn limit(size: f32, least: f32, most: f32) -> f32 {
    match size.is_nan() {
        true => size,
        false => size.min(most).max(least),
    }
}

impl<C: Contents> Flow<'_, C> {
    /// Gives the box everything hangs from its size in a window, and lays it out.
    pub(crate) fn fill(&mut self, root: usize, window: [f32; 2]) {
        let style = &self.styles[root];
        if style.hidden {
            return self.vanish(root);
        } else if style.absolute {
            return self.put_apart(root, style, &Style::default(), window);
        }
        let pads = style.pads();
        let least = style.follow(style.pair(LEAST, window));
        let most = style.follow(style.pair(MOST, window));
        let [width, height] = style.follow(style.pair(SIZE, window));
        let height = limit(height, least[1], most[1]);
        let mut width = limit(width, least[0], most[0]);
        if width.is_nan() {
            let room = Room::Within(limit(window[0], least[0], most[0]));
            width = limit(self.width_of(root, room, height), least[0], most[0]);
        }
        let width = width.max(pads[0]);
        let definite = !height.is_nan();
        let height = match definite {
            true => height,
            false => limit(self.height_at(root, width), least[1], most[1]),
        };
        self.put(
            root,
            style.moved(window),
            [width, height.max(pads[1])],
            definite,
        );
    }

    /// Lays a box out again in the size it has, if nothing did since what is in it changed.
    pub(crate) fn again(&mut self, node: usize) {
        let it = &self.nodes[node];
        if it.unplaced && !it.fresh {
            let [x, y, width, height] = it.place;
            self.put(node, [x, y], [width, height], it.definite);
        }
    }

    /// Whether a box that changed says all it had said to its parent, asked again.
    pub(crate) fn answers_as_before(&mut self, node: usize) -> bool {
        let it = &mut self.nodes[node];
        let old = std::mem::replace(&mut it.answers, Answers::NONE);
        let looked = std::mem::take(&mut it.looks);
        if old.lost || self.styles[node].hidden {
            return false;
        }
        let ([widest, for_widest], [narrowest, for_narrowest]) = (old.widest, old.narrowest);
        let [within, room, for_within] = old.within;
        let is_same = (widest.is_nan() || self.width_of(node, Room::Most, for_widest) == widest)
            && (narrowest.is_nan() || self.width_of(node, Room::Least, for_narrowest) == narrowest)
            && (within.is_nan() || self.width_of(node, Room::Within(room), for_within) == within);
        is_same
            && (looked || !self.nodes[node].looks)
            && (old.heights.iter())
                .all(|[width, height]| width.is_nan() || self.height_at(node, *width) == *height)
    }
}
