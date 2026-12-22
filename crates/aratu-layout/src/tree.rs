//! The boxes and their links, what is known of each, and which of them changed.

use std::collections::BinaryHeap;

use crate::flow::lines::{Item, Line};
use crate::flow::{Contents, Flow, Room};
use crate::style::Style;

pub(crate) const NONE: u32 = u32::MAX;

/// What a box told its parent, NaN if nobody asked; `lost` is an answer no longer here.
#[derive(Clone, Copy)]
pub(crate) struct Answers {
    pub widest: [f32; 2],
    pub narrowest: [f32; 2],
    pub within: [f32; 3],
    pub heights: [[f32; 2]; 2],
    pub lost: bool,
}

impl Answers {
    pub(crate) const NONE: Self = Self {
        widest: [f32::NAN; 2],
        narrowest: [f32::NAN; 2],
        within: [f32::NAN; 3],
        heights: [[f32::NAN; 2]; 2],
        lost: false,
    };

    pub(crate) fn is_empty(&self) -> bool {
        let first = [
            self.widest[0],
            self.narrowest[0],
            self.within[0],
            self.heights[0][0],
        ];
        !self.lost && first.into_iter().all(f32::is_nan)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Node {
    pub parent: u32,
    pub first: u32,
    pub last: u32,
    pub previous: u32,
    pub next: u32,
    pub place: [f32; 4],
    pub answers: Answers,
    pub measured: bool,
    pub looks: bool,
    pub definite: bool,
    pub fresh: bool,
    pub unplaced: bool,
    pub queued: bool,
}

impl Node {
    const NEW: Self = Self {
        parent: NONE,
        first: NONE,
        last: NONE,
        previous: NONE,
        next: NONE,
        place: [0.0; 4],
        answers: Answers::NONE,
        measured: false,
        looks: false,
        definite: false,
        fresh: true,
        unplaced: true,
        queued: false,
    };
}

/// Boxes in columns, by the slots their owner gives them.
#[derive(Default)]
pub struct Tree {
    nodes: Vec<Node>,
    styles: Vec<Style>,
    items: Vec<Item>,
    lines: Vec<Line>,
    changed: Vec<u32>,
    climbing: BinaryHeap<(u32, u32)>,
    settled: Vec<u32>,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a box with no parent and no children in a slot; `measured` says it has content.
    pub fn insert(&mut self, node: usize, style: Style, measured: bool) {
        if node >= self.nodes.len() {
            self.nodes.resize(node + 1, Node::NEW);
            self.styles.resize(node + 1, Style::default());
        }
        self.nodes[node] = Node {
            measured,
            ..Node::NEW
        };
        self.styles[node] = style;
    }

    /// Forgets every slot from `len` on, and gives back the memory of what is no longer there.
    pub fn truncate(&mut self, len: usize) {
        self.nodes.truncate(len);
        self.nodes.shrink_to_fit();
        self.styles.truncate(len);
        self.styles.shrink_to_fit();
        self.changed.shrink_to_fit();
        (self.items, self.lines, self.settled) = (Vec::new(), Vec::new(), Vec::new());
        self.climbing = BinaryHeap::new();
    }

    pub fn style(&self, node: usize) -> &Style {
        &self.styles[node]
    }

    /// The box as the last layout left it: where it is in its parent, and its size.
    pub fn place(&self, node: usize) -> [f32; 4] {
        self.nodes[node].place
    }

    pub fn parent(&self, node: usize) -> Option<usize> {
        slot(self.nodes[node].parent)
    }

    pub fn children(&self, node: usize) -> impl Iterator<Item = usize> {
        let next = |child: &usize| slot(self.nodes[*child].next);
        std::iter::successors(slot(self.nodes[node].first), next)
    }

    /// How many bytes the tree holds on to, in use or not.
    pub fn bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>() + self.styles.capacity() * size_of::<Style>()
    }

    pub fn restyle(&mut self, node: usize, style: Style) {
        self.styles[node] = style;
        self.mark(node);
        self.mark_parent(node);
    }

    /// Makes a box the last child of another.
    pub fn append(&mut self, parent: usize, child: usize) {
        let last = std::mem::replace(&mut self.nodes[parent].last, child as u32);
        match last {
            NONE => self.nodes[parent].first = child as u32,
            last => self.nodes[last as usize].next = child as u32,
        }
        let node = &mut self.nodes[child];
        (node.parent, node.previous, node.next) = (parent as u32, last, NONE);
        self.mark(parent);
    }

    /// Takes a box out of its parent; it keeps its place and what is in it.
    pub fn detach(&mut self, child: usize) {
        let Node {
            parent,
            previous,
            next,
            ..
        } = self.nodes[child];
        if parent == NONE {
            return;
        }
        match previous {
            NONE => self.nodes[parent as usize].first = next,
            previous => self.nodes[previous as usize].next = next,
        }
        match next {
            NONE => self.nodes[parent as usize].last = previous,
            next => self.nodes[next as usize].previous = previous,
        }
        let node = &mut self.nodes[child];
        (node.parent, node.previous, node.next) = (NONE, NONE, NONE);
        self.mark(parent as usize);
    }

    /// Makes these the children of a box, in this order; the ones it had are left without parent.
    pub fn arrange(&mut self, parent: usize, children: impl IntoIterator<Item = usize>) {
        let mut child = std::mem::replace(&mut self.nodes[parent].first, NONE);
        self.nodes[parent].last = NONE;
        while child != NONE {
            let node = &mut self.nodes[child as usize];
            child = node.next;
            (node.parent, node.previous, node.next) = (NONE, NONE, NONE);
        }
        self.mark(parent);
        for child in children {
            self.append(parent, child);
        }
    }

    /// Empties the slot of a box that was taken out, or whose parent's slot was emptied.
    pub fn remove(&mut self, node: usize) {
        self.nodes[node] = Node::NEW;
    }

    /// Says that what is in a box is not what it was.
    pub fn mark(&mut self, node: usize) {
        let it = &mut self.nodes[node];
        if !(it.fresh || it.queued) {
            it.queued = true;
            self.changed.push(node as u32);
        }
    }

    fn mark_parent(&mut self, node: usize) {
        let parent = self.nodes[node].parent;
        if parent != NONE {
            self.mark(parent as usize);
        }
    }

    fn depth(&self, node: u32) -> u32 {
        let mut depth = 0;
        let mut above = self.nodes[node as usize].parent;
        while above != NONE {
            depth += 1;
            above = self.nodes[above as usize].parent;
        }
        depth
    }

    /// Lays out what changed since the last time, and all that hangs from `root` in a window.
    pub fn compute(&mut self, root: usize, window: [f32; 2], contents: &mut impl Contents) {
        let mut changed = std::mem::take(&mut self.changed);
        let mut climbing = std::mem::take(&mut self.climbing);
        let mut settled = std::mem::take(&mut self.settled);
        for node in changed.drain(..) {
            let is_live = self.nodes.get(node as usize).is_some_and(|it| it.queued);
            if is_live {
                climbing.push((self.depth(node), node));
            }
        }
        let mut flow = Flow {
            nodes: &mut self.nodes,
            styles: &self.styles,
            items: &mut self.items,
            lines: &mut self.lines,
            contents,
        };
        while let Some((depth, node)) = climbing.pop() {
            let it = &mut flow.nodes[node as usize];
            if !std::mem::take(&mut it.queued) {
                continue;
            }
            it.unplaced = true;
            let parent = it.parent;
            if flow.answers_as_before(node as usize) || parent == NONE {
                settled.push(node);
                continue;
            }
            let above = &mut flow.nodes[parent as usize];
            if !(above.fresh || above.queued) {
                above.queued = true;
                climbing.push((depth - 1, parent));
            }
        }
        flow.fill(root, window);
        while let Some(node) = settled.pop() {
            flow.again(node as usize);
        }
        (self.changed, self.climbing, self.settled) = (changed, climbing, settled);
    }
}

fn slot(link: u32) -> Option<usize> {
    (link != NONE).then_some(link as usize)
}

/// Asks nothing of any content, for trees that have none.
impl Contents for () {
    fn width(&mut self, _: usize, _: Room) -> f32 {
        0.0
    }

    fn height(&mut self, _: usize, _: f32) -> f32 {
        0.0
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        0.0
    }
}
