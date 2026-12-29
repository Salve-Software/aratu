//! Flexbox layout: sizes are measured from the content up, and positions assigned from the root
//! down.

mod any_height;
pub(crate) mod arranged;
mod baselines;
mod fractions;
mod least;
pub(crate) mod lines;
mod placing;
mod sizes;

use crate::grid::PixelStyle;
use crate::rules::Rules;
use crate::style::{Axis, Style};
use crate::styles::{Common, Styles};
use crate::tree::{Found, Marks, MeasureCache, NONE, Node, slot};
use arranged::answers::Arranged;
use lines::{Item, Line};

const HORIZONTAL: usize = Axis::Horizontal as usize;
const VERTICAL: usize = Axis::Vertical as usize;

/// The width available to a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AvailableWidth {
    MinContent,
    MaxContent,
    Definite(f32),
}

/// Measures the nodes that have content of their own, padding excluded.
pub trait Measure {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32;
    fn height(&mut self, node: usize, width: f32) -> f32;
    fn baseline(&mut self, node: usize, height: f32) -> f32;
}

pub(crate) struct Flow<'a> {
    pub nodes: &'a mut [Node],
    pub styles: &'a Styles,
    pub rules: &'a Rules,
    pub arranged: &'a mut Arranged,
    pub items: &'a mut Vec<Item>,
    pub lines: &'a mut Vec<Line>,
    pub found: &'a mut Found,
    pub contents: &'a mut dyn Measure,
}

fn clamp_size(size: f32, least: f32, most: f32) -> f32 {
    if size.is_nan() {
        size
    } else {
        size.min(most).max(least)
    }
}

impl<'a> Flow<'a> {
    fn style(&self, node: usize) -> PixelStyle<'a> {
        self.styles.of(node)
    }

    pub(crate) fn layout_root(&mut self, root: usize, window: [f32; 2]) {
        let style = self.style(root);
        if style.hidden {
            return self.collapse(root);
        } else if style.absolute {
            let around = Common::of(&Style::DEFAULT, NONE);
            let around = PixelStyle::new(&around, self.styles);
            return self.place_absolute(root, style, around, window);
        }
        self.resolve_padding(root, window[0]);
        let (pads, margins) = (style.padding_size(), style.margins(window[0]));
        let least = style.apply_ratio(style.least(window));
        let most = style.apply_ratio(style.most(window));
        let [width, height] = style.apply_ratio(style.size(window));
        let height = clamp_size(height, least[1], most[1]);
        let mut width = clamp_size(width, least[0], most[0]);
        if width.is_nan() {
            let room = (window[0] - margins[0] - margins[2]).max(0.0);
            let room = AvailableWidth::Definite(clamp_size(room, least[0], most[0]));
            width = clamp_size(self.content_width(root, room, height), least[0], most[0]);
        }
        let width = width.max(pads[0]);
        let definite = !height.is_nan();
        let height = if definite {
            height
        } else {
            clamp_size(self.height_of_content(root, width, true), least[1], most[1])
        };
        let [across, down] = style.relative_offset(window);
        let at = [margins[0] + across, margins[1] + down];
        self.place_node(root, at, [width, height.max(pads[1])], definite);
    }

    fn note_rearranged(&mut self, node: usize) {
        self.nodes[node].marks.add(Marks::REARRANGED);
        self.found.has_rearranged = true;
    }

    fn forget_what_is_inside(&mut self, node: u32) {
        self.nodes[node as usize].laid_in = Node::NO_SIZE;
        self.note_rearranged(node as usize);
    }

    // One may ask for it itself, while it is not done.
    pub(crate) fn lay_out_again(&mut self) {
        while let Some(node) = self.found.to_check.pop() {
            let others = self.found.to_check.len();
            self.relayout(node as usize);
            for at in (others..self.found.to_check.len()).rev() {
                if self.found.to_check[at] == node {
                    self.found.to_check.remove(at);
                }
            }
        }
    }

    fn relayout(&mut self, node: usize) {
        let it = &self.nodes[node];
        if it.fresh {
            return;
        }
        let place = it.place;
        if it.has_rules() {
            let room = self.placed_in(node);
            return self.place_arranged(node, place, room);
        }
        let [x, y, width, height] = place;
        self.place_node(node, [x, y], [width, height], it.definite);
    }

    // One that changed itself is measured again in any case, and asks its children for what it needs.
    pub(crate) fn is_about_to_ask(&self, parent: u32) -> bool {
        let parent = slot(parent).map(|parent| &self.nodes[parent]);
        parent.is_some_and(|it| it.marks.has(Marks::QUEUED) && !it.has_rules())
    }

    pub(crate) fn is_same_size(&mut self, node: usize) -> bool {
        if self.nodes[node].has_rules() {
            return self.is_arranged_the_same(node);
        }
        let it = &mut self.nodes[node];
        let old = std::mem::replace(&mut it.answers, MeasureCache::NONE);
        let looked = std::mem::take(&mut it.looks);
        let is_its_own = !it.definite;
        if old.lost || self.styles.common(node).hidden {
            return false;
        }
        let ([widest, for_widest], [narrowest, for_narrowest]) = (old.widest, old.narrowest);
        let [within, room, for_within] = old.within;
        let is_same = (widest.is_nan()
            || self.content_width(node, AvailableWidth::MaxContent, for_widest) == widest)
            && (narrowest.is_nan()
                || self.content_width(node, AvailableWidth::MinContent, for_narrowest)
                    == narrowest)
            && (within.is_nan()
                || self.content_width(node, AvailableWidth::Definite(room), for_within) == within);
        is_same
            && (looked || !self.nodes[node].looks)
            && (old.heights.iter()).all(|[width, height]| {
                width.is_nan() || self.height_of_content(node, *width, is_its_own) == *height
            })
    }
}
