//! The slots of the mounted nodes.

use std::time::Instant;

use aratu_layout::{Style, Tree};
use aratu_reactive::Signal;
use aratu_scene::{QuadStyle, Rect};
use rustc_hash::FxHashMap;

use super::Host;
use super::drafts::DraftState;
use super::rows::give_height;
use crate::element::source::Source;

pub(super) const ROOT: usize = 0;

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
}

// Which of the elements inside have to be placed again after one was. Quads are written from the
// corner of their pane, so all of them are when it moves, also those that stay in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Reach {
    #[default]
    Unplaced,
    Itself,
    Children,
    All,
}

#[derive(Default)]
pub(super) struct Nodes {
    pub(super) tree: Tree,
    pub(super) pending: Vec<usize>,
    pub(super) frames: Vec<Rect>,
    pub(super) lifts: Vec<f32>,
    pub(super) noted: Vec<bool>,
    pub(super) touched: Vec<bool>,
    pub(super) reach: Vec<Reach>,
    pub(super) generations: Vec<u32>,
    pub(super) sources: Vec<Source>,
    pub(super) floor: u32,
    pub(super) free: Vec<usize>,
    pub(super) freed_count: usize,
    pub(super) sparse_since: Option<Instant>,
    pub(super) measured: FxHashMap<usize, Vec<Signal<[f32; 2]>>>,
}

impl Host {
    pub(super) fn changed_sizes(&self) -> Vec<(Signal<[f32; 2]>, [f32; 2])> {
        let sizes = self.nodes.measured.iter().flat_map(|(node, told)| {
            let Rect { w, h, .. } = self.nodes.frames[*node];
            told.iter().map(move |told| (*told, [w, h]))
        });
        let is_new = |(told, size): &(Signal<[f32; 2]>, [f32; 2])| {
            told.is_alive() && told.get_untracked() != *size
        };
        sizes.filter(is_new).collect()
    }

    pub(super) fn free(&mut self, node: usize) {
        self.nodes.generations[node] = self.nodes.generations[node].wrapping_add(1);
        self.nodes.tree.remove(node);
        self.nodes.lifts[node] = 0.0;
        self.nodes.touched[node] = false;
        self.nodes.reach[node] = Reach::Unplaced;
        self.drafts.states[node] = DraftState::default();
        if node != ROOT {
            self.nodes.free.push(node);
        }
        self.nodes.freed_count += 1;
    }

    pub(super) fn alloc(&mut self, style: QuadStyle) -> usize {
        if let Some(node) = self.nodes.free.pop() {
            self.nodes.frames[node] = Rect::default();
            self.boxes.styles[node] = style;
            return node;
        }
        self.reserve_root();
        self.grow();
        let node = self.nodes.frames.len() - 1;
        self.boxes.styles[node] = style;
        node
    }

    pub(super) fn reserve_root(&mut self) {
        if self.nodes.frames.is_empty() {
            self.grow();
        }
    }

    fn grow(&mut self) {
        self.nodes.frames.push(Rect::default());
        self.nodes.lifts.push(0.0);
        self.nodes.noted.push(false);
        self.nodes.touched.push(false);
        self.nodes.reach.push(Reach::Unplaced);
        self.boxes.styles.push(QuadStyle::default());
        self.boxes.quads.push(None);
        self.labels.of_node.push(None);
        self.pictures.of_node.push(None);
        self.panes.of_node.push(None);
        self.panes.moved.push(None);
        self.nodes.generations.push(self.nodes.floor);
        self.nodes.sources.push(Source::default());
        self.drafts.states.push(DraftState::default());
    }

    pub(super) fn hide(&mut self, node: usize, hidden: bool) {
        let style = self.nodes.tree.style(node);
        self.set_layout_style(node, Style { hidden, ..style });
    }

    pub(super) fn touch(&mut self, mut node: usize) {
        while !self.nodes.touched[node] {
            self.nodes.touched[node] = true;
            match self.nodes.tree.parent(node) {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    pub(super) fn set_layout_style(&mut self, node: usize, style: Style) {
        if self.nodes.tree.style(node) != style {
            if let Some(pane) = self.panes.of_node[node]
                && let Some(rows) = &mut self.panes[pane].rows
                && rows.gap != style.gaps[1].max(0.0)
            {
                rows.gap = style.gaps[1].max(0.0);
                self.resize_spacer(pane);
            }
            self.nodes.tree.restyle(node, style);
            self.pending.layout = true;
            self.touch(node);
        }
    }

    pub(super) fn set_layout_height(&mut self, node: usize, height: f32) {
        let mut style = self.nodes.tree.style(node);
        give_height(&mut style, height);
        self.set_layout_style(node, style);
    }

    pub(super) fn node_ref(&self, node: usize) -> NodeRef {
        NodeRef {
            node,
            generation: self.nodes.generations[node],
        }
    }

    pub(super) fn is_alive(&self, target: NodeRef) -> bool {
        self.nodes.generations.get(target.node) == Some(&target.generation)
    }
}
