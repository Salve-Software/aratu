//! The slots of the mounted elements, and how a change in one reaches the ones it is in.

use aratu_layout::{Length, Side, Style};
use aratu_scene::{QuadStyle, Rect};

use super::Host;

/// A node and its slot's generation, so that nothing reaches whatever takes the slot next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeRef {
    pub(super) node: usize,
    generation: u32,
}

impl NodeRef {
    /// The node's slot and generation in one number, as assistive technologies identify it.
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

impl Host {
    /// Gives back the slot of a node that is no more, whose references reach nothing from now on.
    pub(super) fn free(&mut self, node: usize) {
        self.generations[node] = self.generations[node].wrapping_add(1);
        self.tree.remove(node);
        self.lifts[node] = 0.0;
        self.touched[node] = false;
        self.resized[node] = false;
        self.free_nodes.push(node);
        self.freed += 1;
    }

    /// A slot that is free or new, for a node with nothing in it yet.
    pub(super) fn alloc(&mut self, style: QuadStyle) -> usize {
        if let Some(node) = self.free_nodes.pop() {
            self.frames[node] = Rect::default();
            self.styles[node] = style;
            return node;
        }
        self.frames.push(Rect::default());
        self.lifts.push(0.0);
        self.noted.push(false);
        self.touched.push(false);
        self.resized.push(false);
        self.styles.push(style);
        self.quads.push(None);
        self.label_of.push(None);
        self.picture_of.push(None);
        self.pane_of.push(None);
        self.moved_of.push(None);
        self.generations.push(self.generation_floor);
        self.frames.len() - 1
    }

    /// Takes a node and what is in it out of the layout, or puts it back.
    pub(super) fn hide(&mut self, node: usize, hidden: bool) {
        let style = *self.tree.style(node);
        self.set_layout_style(node, Style { hidden, ..style });
    }

    pub(super) fn touch(&mut self, mut node: usize) {
        while !self.touched[node] {
            self.touched[node] = true;
            match self.tree.parent(node) {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    pub(super) fn set_layout_style(&mut self, node: usize, style: Style) {
        if *self.tree.style(node) != style {
            if let Some(pane) = self.pane_of[node]
                && let Some(rows) = &mut self.panes[pane].rows
                && rows.gap != style.gap.max(0.0)
            {
                rows.gap = style.gap.max(0.0);
                self.resize_spacer(pane);
            }
            self.tree.restyle(node, style);
            self.layout_dirty = true;
            self.touch(node);
        }
    }

    pub(super) fn set_layout_height(&mut self, node: usize, height: f32) {
        let mut style = *self.tree.style(node);
        style.set(Side::Height, Length::Points(height));
        self.set_layout_style(node, style);
    }

    pub(super) fn node_ref(&self, node: usize) -> NodeRef {
        NodeRef {
            node,
            generation: self.generations[node],
        }
    }

    pub(super) fn holds(&self, target: NodeRef) -> bool {
        self.generations.get(target.node) == Some(&target.generation)
    }
}
