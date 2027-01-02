use std::collections::{BTreeMap, BinaryHeap};

use crate::flow::arranged::answers::Arranged;
use crate::flow::lines::{Item, Line};
use crate::flow::{AvailableWidth, Flow, Measure};
use crate::grid::Grid;
use crate::laid::Laid;
use crate::rules::Rules;
use crate::style::{Joins, Style};
use crate::styles::{Lies, Styles};

pub(crate) const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
pub(crate) struct MeasureCache {
    pub widest: [f32; 2],
    pub narrowest: [f32; 2],
    pub within: [f32; 3],
    pub heights: [[f32; 2]; 2],
    pub lost: bool,
}

impl MeasureCache {
    pub(crate) const NONE: Self = Self {
        widest: [f32::NAN; 2],
        narrowest: [f32::NAN; 2],
        within: [f32::NAN; 3],
        heights: [[f32::NAN; 2]; 2],
        lost: false,
    };

    pub(crate) const LOST: Self = Self {
        lost: true,
        ..Self::NONE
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

// What is true of a node, a bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marks(u8);

impl Marks {
    pub(crate) const RULES: Self = Self(1);
    pub(crate) const FRACTIONS: Self = Self(1 << 1);

    pub(crate) const QUEUED: Self = Self(1);
    pub(crate) const REARRANGED: Self = Self(1 << 1);
    pub(crate) const UNDER_A_ROW: Self = Self(1 << 2);
    pub(crate) const AS_CHILDREN: Self = Self(1 << 3);
    pub(crate) const JOINS: Self = Self(1 << 4);

    pub(crate) fn are_any(self) -> bool {
        self.0 != 0
    }

    pub(crate) fn has(self, mark: Self) -> bool {
        self.0 & mark.0 != 0
    }

    pub(crate) fn add(&mut self, mark: Self) {
        self.0 |= mark.0;
    }

    pub(crate) fn take(&mut self, mark: Self) -> bool {
        let had = self.has(mark);
        self.0 &= !mark.0;
        had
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
    pub laid_in: [f32; 2],
    pub answers: MeasureCache,
    pub measured: bool,
    pub covers: bool,
    pub ways: Marks,
    pub looks: bool,
    pub definite: bool,
    pub fresh: bool,
    pub laid: Laid,
    pub marks: Marks,
}

impl Node {
    pub(crate) const NEW: Self = Self {
        parent: NONE,
        first: NONE,
        last: NONE,
        previous: NONE,
        next: NONE,
        place: [0.0; 4],
        laid_in: Self::NO_SIZE,
        answers: MeasureCache::NONE,
        measured: false,
        covers: false,
        ways: Marks(0),
        looks: false,
        definite: false,
        fresh: true,
        laid: Laid::Never,
        marks: Marks(0),
    };

    pub(crate) const NO_SIZE: [f32; 2] = [f32::NAN; 2];

    pub(crate) const ANY_HEIGHT: f32 = f32::NEG_INFINITY;

    pub(crate) fn has_rules(&self) -> bool {
        self.ways.has(Marks::RULES)
    }

    // One may be measured, for the box that it is in, and not placed.
    pub(crate) fn has_nothing_to_forget(&self) -> bool {
        self.fresh && self.answers.is_empty()
    }

    pub(crate) fn is_laid_out(&self) -> bool {
        !self.laid_in[0].is_nan()
    }

    pub(crate) fn is_laid_in(&self, [width, height]: [f32; 2], definite: bool) -> bool {
        let [laid_width, laid_height] = self.laid_in;
        let is_as_tall = laid_height == height || laid_height == Self::ANY_HEIGHT;
        laid_width == width && is_as_tall && self.laid.holds_if(definite)
    }

    pub(crate) fn is_placed_with(&self, size: [f32; 2], definite: bool) -> bool {
        let [.., width, height] = self.place;
        let is_laid_out = self.is_laid_in(size, definite);
        self.definite == definite && [width, height] == size && (self.first == NONE || is_laid_out)
    }

    pub(crate) fn has_places_inside(&self) -> bool {
        self.laid != Laid::Never
    }

    pub(crate) fn forget_places(&mut self) {
        self.forget_answers();
        (self.place, self.fresh) = ([0.0; 4], true);
        (self.laid_in, self.laid) = (Self::NO_SIZE, Laid::Never);
    }

    fn forget_answers(&mut self) {
        (self.answers, self.looks) = (MeasureCache::NONE, false);
    }
}

#[derive(Default)]
pub(crate) struct Found {
    pub to_check: Vec<u32>,
    pub has_rearranged: bool,
    pub least_heights: BTreeMap<u32, [f32; 2]>,
}

/// A tree of nodes in columns, indexed by the caller's slots.
#[derive(Default)]
pub struct Tree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) styles: Styles,
    pub(crate) rules: Rules,
    pub(crate) arranged: Arranged,
    items: Vec<Item>,
    lines: Vec<Line>,
    changed: Vec<u32>,
    strays: Vec<u32>,
    climbing: BinaryHeap<(u32, u32)>,
    pub(crate) found: Found,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes room for so many more nodes at once.
    pub fn reserve(&mut self, nodes: usize) {
        self.nodes.reserve(nodes);
        self.styles.reserve(nodes);
    }

    /// Adds a node without parent or children; `measured` means it has content of its own.
    pub fn insert(&mut self, node: usize, style: Style, measured: bool) {
        let new = Node {
            measured,
            ..Node::NEW
        };
        if node < self.nodes.len() {
            self.drop_node_from_rules(node);
            self.nodes[node] = new;
        } else {
            self.nodes.resize(node, Node::NEW);
            self.nodes.push(new);
        }
        self.styles.insert(node, &style);
    }

    /// Has an absolute node with no insets cover its parent also where that has rules, which do not
    /// get to know of it.
    pub fn cover(&mut self, node: usize) {
        self.nodes[node].covers = true;
        self.note_parts(node);
    }

    // Makes room for so many slots, if there is less.
    pub(crate) fn reach(&mut self, len: usize) {
        if len > self.nodes.len() {
            self.nodes.resize(len, Node::NEW);
            self.styles.reach(len);
        }
    }

    /// Drops every slot from `len` on, and frees their memory.
    pub fn truncate(&mut self, len: usize) {
        (len..self.nodes.len()).for_each(|node| self.drop_rules(node));
        self.nodes.truncate(len);
        self.nodes.shrink_to_fit();
        self.styles.truncate(len);
        self.changed.shrink_to_fit();
        (self.items, self.lines) = (Vec::new(), Vec::new());
        self.found.to_check = Vec::new();
        self.rules.truncate(len);
        self.arranged.truncate(len);
        self.climbing = BinaryHeap::new();
    }

    pub fn style(&self, node: usize) -> Style {
        self.styles.get(node)
    }

    pub fn may_cover(&self, node: usize) -> bool {
        self.styles.common(node).stacking.may_cover()
    }

    pub fn is_relative(&self, node: usize) -> bool {
        self.styles.common(node).stacking.is_relative()
    }

    /// Returns the position in the parent and the size, from the last layout: whole pixels, in points.
    pub fn rect(&self, node: usize) -> [f32; 4] {
        (self.nodes[node].place).map(|pixels| self.styles.grid.points(pixels))
    }

    /// Returns the right and the bottom of a node in its parent, with its margins there.
    pub fn end(&self, node: usize) -> [f32; 2] {
        let [x, y, width, height] = self.nodes[node].place;
        let [right, bottom] = if self.styles.common(node).margins.are_given() {
            self.margins_after(node)
        } else {
            [0.0; 2]
        };
        [x + width + right, y + height + bottom].map(|pixels| self.styles.grid.points(pixels))
    }

    #[inline(never)]
    fn margins_after(&self, node: usize) -> [f32; 2] {
        let own = self.styles.of(node);
        let [_, _, right, bottom] = if let Some(parent) = slot(self.nodes[node].parent) {
            let around = self.styles.of(parent);
            let within = self.nodes[parent].place[2] - around.padding_size()[0];
            own.margins_in(around, within)
        } else {
            own.margins(0.0)
        };
        [right, bottom]
    }

    /// Returns the padding as the layout rounds it: left, top, right and bottom.
    pub fn padding(&self, node: usize) -> [f32; 4] {
        (self.pads(node)).map(|pixels| self.styles.grid.points(pixels))
    }

    /// Returns what is between the columns and between the rows of a node.
    pub fn gaps(&self, node: usize) -> [f32; 2] {
        self.styles.common(node).gaps.get()
    }

    /// Returns where the content of a node is in it, padding excluded, and its size.
    pub fn content_rect(&self, node: usize) -> [f32; 4] {
        let [_, _, width, height] = self.nodes[node].place;
        let [left, top, right, bottom] = self.pads(node);
        let (width, height) = (width - left - right, height - top - bottom);
        [left, top, width.max(0.0), height.max(0.0)].map(|pixels| self.styles.grid.points(pixels))
    }

    fn pads(&self, node: usize) -> [f32; 4] {
        self.styles.of(node).pads()
    }

    pub fn parent(&self, node: usize) -> Option<usize> {
        slot(self.nodes[node].parent)
    }

    pub fn children(&self, node: usize) -> impl Iterator<Item = usize> {
        let next = |child: &usize| self.next_sibling(*child);
        std::iter::successors(self.first_child(node), next)
    }

    pub fn first_child(&self, node: usize) -> Option<usize> {
        slot(self.nodes[node].first)
    }

    pub fn next_sibling(&self, node: usize) -> Option<usize> {
        slot(self.nodes[node].next)
    }

    pub fn previous_sibling(&self, node: usize) -> Option<usize> {
        slot(self.nodes[node].previous)
    }

    /// Returns the bytes allocated.
    pub fn bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>()
            + self.styles.bytes()
            + self.rules.bytes()
            + self.arranged.bytes()
    }

    /// Says how a node lies in the column around it, with the style that it has and with the next ones.
    pub fn join(&mut self, node: usize, joins: Joins) {
        self.nodes[node].marks.take(Marks::AS_CHILDREN);
        self.lie_as(node, joins.into(), false);
    }

    fn lie_as(&mut self, node: usize, lies: Lies, borrows: bool) -> bool {
        let has_other_padding = self.styles.borrow_padding(node, borrows);
        if lies == self.lies(node) && !has_other_padding {
            return false;
        }
        self.styles.lie(node, lies);
        if lies == Lies::default() {
            self.nodes[node].marks.take(Marks::JOINS);
            self.leave_row_above(node);
        } else {
            self.nodes[node].marks.add(Marks::JOINS);
        }
        self.mark_dirty(node);
        self.mark_parent(node);
        true
    }

    pub(crate) fn leave_row_above(&mut self, node: usize) {
        if self.nodes[node].marks.take(Marks::UNDER_A_ROW) {
            self.nodes[node].laid_in = Node::NO_SIZE;
            self.mark_dirty(node);
        }
    }

    /// Has a column keep its children off its padding, also those that go to the edges.
    pub fn keep_padding(&mut self, node: usize) {
        self.styles.keep_padding(node);
    }

    /// Has a column without a padding lie as what it shows: one that goes to the edges does so, and the rest
    /// stays in the padding of the column around.
    pub fn join_as_children(&mut self, node: usize) {
        self.nodes[node].marks.add(Marks::AS_CHILDREN);
        if self.nodes[node].first != NONE {
            self.follow_children(node);
        }
    }

    pub fn is_hidden(&self, node: usize) -> bool {
        self.styles.common(node).hidden
    }

    /// Asks the column around a node that came, was hidden or lies otherwise whether it goes to the edges,
    /// if it joins `as_children`. Returns that column if this changed.
    pub fn follow_child(&mut self, child: usize) -> Option<usize> {
        let around = slot(self.nodes[child].parent)?;
        if !self.goes_by_children(around) {
            return None;
        }
        let is_there = self.styles.common(child).in_flow();
        let had_rows = self.lies(around).covers_sides();
        let had_others = !had_rows || self.styles.borrows_padding(around);
        let may_have = [
            had_rows || is_there && self.lies(child).covers_sides(),
            had_others || is_there && self.keeps_off_edges(child),
        ];
        let (lies, borrows) = self.lies_of_children(around, may_have);
        self.lie_as(around, lies, borrows).then_some(around)
    }

    /// Returns whether a node was told to join `as_children`.
    #[inline]
    pub fn goes_by_children(&self, node: usize) -> bool {
        self.nodes[node].marks.has(Marks::AS_CHILDREN)
    }

    /// Asks a column itself, after all that is in it may have changed. Returns whether it lies otherwise.
    pub fn follow_children(&mut self, node: usize) -> bool {
        if !self.goes_by_children(node) {
            return false;
        }
        let (lies, borrows) = self.lies_of_children(node, [true; 2]);
        self.lie_as(node, lies, borrows)
    }

    fn keeps_off_edges(&self, node: usize) -> bool {
        !self.lies(node).covers_sides() || self.styles.borrows_padding(node)
    }

    // How a column lies by what it shows, and whether it borrows a padding, as one with rows and others does.
    fn lies_of_children(&self, node: usize, may_have: [bool; 2]) -> (Lies, bool) {
        if !self.styles.is_plain_column(node) {
            return (Lies::default(), false);
        }
        let is_there = |child: &usize| self.styles.common(*child).in_flow();
        let there = || self.children(node).filter(is_there);
        let before = |child: &usize| slot(self.nodes[*child].previous);
        let mut from_last = std::iter::successors(slot(self.nodes[node].last), before);
        let lies = |child: Option<usize>| child.map_or(Lies::default(), |child| self.lies(child));
        let (first, last) = (lies(there().next()), lies(from_last.find(is_there)));
        let [may_have_rows, may_have_others] = may_have;
        let has_rows = may_have_rows && there().any(|child| self.lies(child).covers_sides());
        let has_others =
            has_rows && may_have_others && there().any(|child| self.keeps_off_edges(child));
        (Lies::of_all(first, last, has_rows), has_others)
    }

    /// Returns whether a node joins something, or will as soon as its children do.
    pub fn may_join(&self, node: usize) -> bool {
        let marks = self.nodes[node].marks;
        marks.has(Marks::AS_CHILDREN) || marks.has(Marks::JOINS)
    }

    pub fn joins(&self, node: usize) -> Joins {
        self.lies(node).into()
    }

    fn lies(&self, node: usize) -> Lies {
        self.styles.lies(node)
    }

    pub fn restyle(&mut self, node: usize, style: Style) {
        let turns = self.styles.common(node).direction != style.direction;
        self.styles.set(node, &style);
        if turns {
            self.note_turn(node);
            self.forget_paddings_in(node);
        }
        self.note_parts(node);
        self.mark_dirty(node);
        self.mark_parent(node);
    }

    /// Adds a node as the last child of another.
    pub fn append(&mut self, parent: usize, child: usize) {
        let last = std::mem::replace(&mut self.nodes[parent].last, child as u32);
        match last {
            NONE => self.nodes[parent].first = child as u32,
            last => self.nodes[last as usize].next = child as u32,
        }
        let node = &mut self.nodes[child];
        (node.parent, node.previous, node.next) = (parent as u32, last, NONE);
        self.note_stray(child, parent);
        self.mark_dirty(parent);
    }

    /// Adds a node right before another that has a parent.
    pub fn insert_before(&mut self, next: usize, child: usize) {
        let Node {
            parent, previous, ..
        } = self.nodes[next];
        self.nodes[next].previous = child as u32;
        match previous {
            NONE => self.nodes[parent as usize].first = child as u32,
            previous => self.nodes[previous as usize].next = child as u32,
        }
        let node = &mut self.nodes[child];
        (node.parent, node.previous, node.next) = (parent, previous, next as u32);
        self.note_stray(child, parent as usize);
        self.mark_dirty(parent as usize);
    }

    // One that was laid out keeps its place in a parent that was not, until that one is. A hidden
    // one never is.
    fn note_stray(&mut self, child: usize, parent: usize) {
        if self.styles.has_parts_to_note {
            self.forget_padding(child);
            self.note_parts(child);
        }
        if self.nodes[parent].fresh && !self.nodes[child].fresh {
            self.strays.push(child as u32);
        }
    }

    /// Links a node that has no parent after the last of others that have none, for `adopt`.
    pub fn link(&mut self, last: usize, node: usize) {
        self.nodes[last].next = node as u32;
        self.nodes[node].previous = last as u32;
    }

    /// Gives a new node its children: all from `first` to `last`, linked before.
    pub fn adopt(&mut self, parent: usize, [first, last]: [usize; 2]) {
        let node = &mut self.nodes[parent];
        (node.first, node.last) = (first as u32, last as u32);
        let mut child = first as u32;
        while child != NONE {
            let node = &mut self.nodes[child as usize];
            node.parent = parent as u32;
            if !node.fresh {
                self.strays.push(child);
            }
            child = node.next;
        }
        self.note_parts_of_children(parent);
    }

    /// Removes a node from its parent, or from those that it is linked to, keeping its children.
    pub fn detach(&mut self, child: usize) {
        if self.styles.borrows_padding(child) {
            self.forget_padding(child);
        }
        let Node {
            parent,
            previous,
            next,
            ..
        } = self.nodes[child];
        if let Some(before) = slot(previous) {
            self.nodes[before].next = next;
        } else if let Some(parent) = slot(parent) {
            self.nodes[parent].first = next;
        }
        if let Some(after) = slot(next) {
            self.nodes[after].previous = previous;
        } else if let Some(parent) = slot(parent) {
            self.nodes[parent].last = previous;
        }
        let node = &mut self.nodes[child];
        (node.parent, node.previous, node.next) = (NONE, NONE, NONE);
        if let Some(parent) = slot(parent) {
            self.mark_dirty(parent);
        }
    }

    /// Replaces the children of a node.
    pub fn set_children(&mut self, parent: usize, children: impl IntoIterator<Item = usize>) {
        let mut child = std::mem::replace(&mut self.nodes[parent].first, NONE);
        self.nodes[parent].last = NONE;
        while child != NONE {
            let node = &mut self.nodes[child as usize];
            child = node.next;
            (node.parent, node.previous, node.next) = (NONE, NONE, NONE);
        }
        self.mark_dirty(parent);
        for child in children {
            self.append(parent, child);
        }
    }

    /// Clears the slot of a detached node.
    #[inline]
    pub fn remove(&mut self, node: usize) {
        self.drop_node_from_rules(node);
        self.nodes[node] = Node::NEW;
        self.styles.clear(node);
    }

    /// Takes a node out of the layout with all that is in it, or back into it. Returns whether that is new.
    pub fn hide(&mut self, node: usize, is_hidden: bool) -> bool {
        if self.styles.common(node).hidden == is_hidden {
            return false;
        }
        self.styles.hide(node, is_hidden);
        self.note_parts(node);
        self.mark_dirty(node);
        self.mark_parent(node);
        true
    }

    /// Marks the content of a node as changed.
    pub fn mark_dirty(&mut self, node: usize) {
        let it = &mut self.nodes[node];
        if !(it.marks.has(Marks::QUEUED) || it.has_nothing_to_forget()) {
            it.marks.add(Marks::QUEUED);
            self.changed.push(node as u32);
        }
    }

    pub(crate) fn mark_parent(&mut self, node: usize) {
        let parent = self.nodes[node].parent;
        if parent != NONE {
            self.mark_dirty(parent as usize);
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

    /// Lays out what changed since the last call, in a window of this size and with so many pixels to
    /// a point. Returns whether something moved in a node that stays as it was, for `take_rearranged`.
    pub fn compute(
        &mut self,
        root: usize,
        window: [f32; 2],
        scale: f32,
        contents: &mut dyn Measure,
    ) -> bool {
        self.compute_on(Grid::new(scale), root, window, contents);
        std::mem::take(&mut self.found.has_rearranged)
    }

    /// Whether something may have moved in a node that neither changed nor got another size, since it was
    /// asked last. If so, the one around it changed, got another size or says the same.
    pub fn take_rearranged(&mut self, node: usize) -> bool {
        self.nodes[node].marks.take(Marks::REARRANGED)
    }

    /// Returns whether all that is in a node stays where it is while only the height of the node changes.
    /// It is known from the first such change on, and `false` until then.
    pub fn is_the_same_at_any_height(&self, node: usize) -> bool {
        self.nodes[node].laid_in[1] == Node::ANY_HEIGHT
    }

    fn start_again(&mut self, grid: Grid) {
        self.styles.grid = grid;
        for node in &mut self.nodes {
            node.forget_places();
        }
        self.arranged.forget_all();
    }

    pub(crate) fn compute_on(
        &mut self,
        grid: Grid,
        root: usize,
        window: [f32; 2],
        contents: &mut dyn Measure,
    ) {
        if self.styles.grid != grid {
            self.start_again(grid);
        }
        if !self.rules.is_empty() {
            self.arranged.reach(self.nodes.len(), self.rules.places());
        }
        let mut changed = std::mem::take(&mut self.changed);
        let mut climbing = std::mem::take(&mut self.climbing);
        for node in changed.drain(..) {
            let is_live = |it: &Node| it.marks.has(Marks::QUEUED);
            if self.nodes.get(node as usize).is_some_and(is_live) {
                climbing.push((self.depth(node), node));
            }
        }
        if self.styles.has_said_spaces() {
            self.note_fractions(root);
        }
        let mut flow = Flow {
            nodes: &mut self.nodes,
            styles: &self.styles,
            rules: &self.rules,
            arranged: &mut self.arranged,
            items: &mut self.items,
            lines: &mut self.lines,
            found: &mut self.found,
            contents,
        };
        while let Some((depth, node)) = climbing.pop() {
            let it = &mut flow.nodes[node as usize];
            if !it.marks.take(Marks::QUEUED) {
                continue;
            }
            it.laid_in = Node::NO_SIZE;
            let (parent, has_rules) = (it.parent, it.has_rules());
            if !has_rules && flow.is_about_to_ask(parent) {
                flow.nodes[node as usize].forget_answers();
                continue;
            }
            if flow.is_same_size(node as usize) || parent == NONE {
                flow.found.to_check.push(node);
                continue;
            }
            let above = &mut flow.nodes[parent as usize];
            if !(above.marks.has(Marks::QUEUED) || above.has_nothing_to_forget()) {
                above.marks.add(Marks::QUEUED);
                climbing.push((depth - 1, parent));
            }
        }
        flow.layout_root(root, window.map(|side| grid.pixels(side)));
        flow.lay_out_again();
        flow.found.least_heights.clear();
        (self.strays).retain(|stray| flow.is_still_a_stray(*stray, root));
        (self.changed, self.climbing) = (changed, climbing);
    }
}

pub(crate) fn slot(link: u32) -> Option<usize> {
    (link != NONE).then_some(link as usize)
}

impl Measure for () {
    fn width(&mut self, _: usize, _: AvailableWidth) -> f32 {
        0.0
    }

    fn height(&mut self, _: usize, _: f32) -> f32 {
        0.0
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        0.0
    }
}
