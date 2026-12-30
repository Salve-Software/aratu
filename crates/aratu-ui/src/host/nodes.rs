//! The slots of the mounted nodes.

use std::rc::Rc;
use std::time::Instant;

use aratu_layout::{Arrange, Axis, Measure, Style, Tree};
use aratu_reactive::Signal;
use aratu_scene::{FreeSlots, QuadStyle, Rect};
use rustc_hash::FxHashMap;

use super::Host;
use super::columns::{ROOM_AT_FIRST, lengthen};
use super::drafts::state::DraftState;
use super::rows::give_length;
use crate::element::source::Source;

pub(super) const ROOT: usize = 0;

const SLOTS_AT_ONCE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeRef {
    pub(super) node: usize,
    generation: u32,
}

impl NodeRef {
    pub(crate) fn id(self) -> u64 {
        u64::from(self.generation) << 32 | self.node as u64
    }

    pub(crate) fn from_id(id: u64) -> Self {
        Self {
            node: (id & u64::from(u32::MAX)) as usize,
            generation: (id >> 32) as u32,
        }
    }

    pub(crate) fn after(self, place: usize) -> Self {
        Self {
            node: self.node + place,
            ..self
        }
    }
}

// Which of the elements inside have to be placed again after one was. Quads are written from the
// corner of their pane, so all of them are when it moves, also those that stay in the window. With
// `Outside` all in there is where it was, and is not even looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Reach {
    #[default]
    Unplaced,
    Outside,
    Itself,
    Children,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Touched {
    #[default]
    No,
    InPlace,
    FromRoot,
}

#[derive(Default)]
pub(super) struct Nodes {
    pub(super) tree: Tree,
    pub(super) count: usize,
    pub(super) pending: Vec<usize>,
    pub(super) frames: Vec<Rect>,
    pub(super) lifts: Vec<[f32; 2]>,
    pub(super) noted: Vec<bool>,
    pub(super) touched: Vec<Touched>,
    pub(super) in_place: Vec<NodeRef>,
    pub(super) has_rearranged: bool,
    pub(super) reach: Vec<Reach>,
    pub(super) generations: Vec<u32>,
    pub(super) sources: Vec<Source>,
    pub(super) floor: u32,
    pub(super) free: FreeSlots,
    pub(super) freed_count: usize,
    pub(super) sparse_since: Option<Instant>,
    pub(super) measured: FxHashMap<usize, Vec<Signal<[f32; 2]>>>,
    pub(super) resized: Vec<usize>,
}

impl Nodes {
    pub(super) fn lay_out(
        &mut self,
        root: usize,
        (width, height, scale): (f32, f32, f32),
        contents: &mut dyn Measure,
    ) {
        self.has_rearranged |= (self.tree).compute(root, [width, height], scale, contents);
    }

    // How far a row reaches in what holds it, once it is laid out.
    #[inline]
    pub(super) fn end_along(&self, node: usize, axis: Axis) -> Option<f32> {
        let [right, bottom] = self.tree.end(node);
        let end = axis.component(right, bottom);
        end.is_finite().then(|| end.max(1.0))
    }

    pub(super) fn note_size(&mut self, node: usize) {
        if self.measured.contains_key(&node) {
            self.resized.push(node);
        }
    }
}

impl Host {
    pub(super) fn ancestors(&self, node: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(node, |node| self.nodes.tree.parent(*node))
    }

    pub(super) fn is_within(&self, node: usize, outer: usize) -> bool {
        self.ancestors(Some(node)).any(|around| around == outer)
    }

    pub(super) fn is_attached(&self, node: usize) -> bool {
        let last = self.ancestors(Some(node)).last();
        last == Some(ROOT) || last == self.overlays.root_node()
    }

    pub(super) fn changed_sizes(&mut self) -> Vec<(Signal<[f32; 2]>, [f32; 2])> {
        if self.nodes.resized.is_empty() {
            return Vec::new();
        }
        let Nodes {
            measured,
            resized,
            frames,
            ..
        } = &mut self.nodes;
        let resized = resized.drain(..);
        let sizes = resized.filter_map(|node| Some((measured.get(&node)?, frames[node])));
        let sizes = sizes.flat_map(|(told, Rect { w, h, .. })| {
            let told = told.iter();
            told.map(move |told| (*told, [w, h]))
        });
        let is_new = |(told, size): &(Signal<[f32; 2]>, [f32; 2])| {
            told.is_alive() && told.get_untracked() != *size
        };
        sizes.filter(is_new).collect()
    }

    pub(super) fn free(&mut self, node: usize) {
        self.nodes.generations[node] = self.nodes.generations[node].wrapping_add(1);
        self.nodes.tree.remove(node);
        self.nodes.lifts[node] = [0.0; 2];
        self.nodes.touched[node] = Touched::No;
        self.nodes.reach[node] = Reach::Unplaced;
        self.drafts.states[node] = DraftState::default();
        self.masks.forget(node);
        self.mirror.forget(node);
        if node != ROOT {
            self.nodes.free.add(node);
        }
        self.nodes.freed_count += 1;
    }

    pub(super) fn alloc(&mut self, style: QuadStyle) -> usize {
        let node = if let Some(node) = self.nodes.free.take_from(0) {
            self.nodes.frames[node] = Rect::default();
            node
        } else {
            self.reserve_root();
            self.add_slots(1)
        };
        self.boxes.styles[node] = style;
        node
    }

    // Slots that follow each other, of one generation, so that their numbers do too.
    pub(super) fn alloc_run(&mut self, count: usize) -> usize {
        let Some(first) = self.nodes.free.take_run(count) else {
            self.reserve_root();
            return self.add_slots(count);
        };
        let run = first..first + count;
        self.nodes.frames[run.clone()].fill(Rect::default());
        let generations = &mut self.nodes.generations[run];
        let newest = generations.iter().copied().max().unwrap_or_default();
        generations.fill(newest);
        first
    }

    pub(super) fn reserve_root(&mut self) {
        if self.nodes.count == 0 {
            self.add_slots(1);
        }
    }

    fn add_slots(&mut self, count: usize) -> usize {
        let first = self.nodes.count;
        self.nodes.count += count;
        if self.nodes.count > self.nodes.frames.len() {
            self.grow(self.nodes.count.next_multiple_of(SLOTS_AT_ONCE));
        }
        first
    }

    #[cold]
    fn grow(&mut self, len: usize) {
        if self.nodes.frames.is_empty() {
            self.nodes.tree.reserve(ROOM_AT_FIRST);
        }
        lengthen(&mut self.nodes.frames, len, Rect::default());
        lengthen(&mut self.nodes.lifts, len, [0.0; 2]);
        lengthen(&mut self.nodes.noted, len, false);
        lengthen(&mut self.nodes.touched, len, Touched::No);
        lengthen(&mut self.nodes.reach, len, Reach::Unplaced);
        lengthen(&mut self.boxes.styles, len, QuadStyle::default());
        lengthen(&mut self.boxes.quads, len, None);
        self.labels.of_node.grow(len);
        self.pictures.of_node.grow(len);
        self.panes.of_node.grow(len);
        self.panes.moved.grow(len);
        lengthen(&mut self.nodes.generations, len, self.nodes.floor);
        lengthen(&mut self.nodes.sources, len, Source::default());
        lengthen(&mut self.drafts.states, len, DraftState::default());
    }

    pub(super) fn hide(&mut self, node: usize, is_hidden: bool) {
        let is_empty = if self.drafts.is_waiting(node) {
            self.drafts.hide_if_shown_at_times(node, is_hidden)
        } else {
            let pane = self.panes.of_node.get(node);
            let region = pane.and_then(|pane| self.panes[pane].region.as_mut());
            region.is_some_and(|region| region.hide(is_hidden))
        };
        if self.nodes.tree.hide(node, is_hidden || is_empty) {
            self.join_around(node);
            self.pending.layout = true;
            self.touch(node);
            self.look_for_another_next_field();
        }
    }

    pub(super) fn touch(&mut self, node: usize) {
        self.touch_up(node, Touched::FromRoot);
    }

    pub(super) fn touch_in_place(&mut self, node: usize) {
        self.touch_up(node, Touched::InPlace);
    }

    fn touch_up(&mut self, mut node: usize, how: Touched) {
        while self.nodes.touched[node] < how {
            self.nodes.touched[node] = how;
            match self.nodes.tree.parent(node) {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    pub(super) fn set_layout_style(&mut self, node: usize, style: Style) {
        if self.nodes.tree.style(node) != style {
            let gap = style.gaps()[style.direction as usize].max(0.0);
            if let Some(pane) = self.panes.of_node.get(node)
                && let Some(rows) = &mut self.panes[pane].rows
                && rows.gap != gap
            {
                rows.gap = gap;
                self.resize_spacer(pane);
            }
            self.nodes.tree.restyle(node, style);
            self.pending.layout = true;
            self.touch(node);
        }
    }

    pub(super) fn set_rules(&mut self, node: usize, rules: Option<Rc<dyn Arrange>>) {
        let is_same = match (self.nodes.tree.rules(node), &rules) {
            (Some(before), Some(now)) => Rc::ptr_eq(before, now),
            (before, now) => before.is_none() && now.is_none(),
        };
        if !is_same {
            self.nodes.tree.arrange(node, rules);
            self.pending.layout = true;
            self.touch(node);
        }
    }

    pub(super) fn set_length_along(&mut self, node: usize, axis: Axis, length: f32) {
        let mut style = self.nodes.tree.style(node);
        give_length(&mut style, axis, length);
        self.set_layout_style(node, style);
    }

    pub(super) fn node_ref(&self, node: usize) -> NodeRef {
        NodeRef {
            node,
            generation: self.nodes.generations[node],
        }
    }

    pub(super) fn is_there(&self, target: NodeRef) -> bool {
        self.is_alive(target) && self.is_attached(target.node)
    }

    pub(super) fn is_alive(&self, target: NodeRef) -> bool {
        self.nodes.generations.get(target.node) == Some(&target.generation)
    }
}
