//! Which nodes lay out their children by rules of their own, and what is in them that rules ask for.

use std::rc::Rc;

use crate::arrange::{Arrange, Inside};
use crate::tree::{Marks, NONE};
use crate::{Axis, Tree};

#[derive(Default)]
pub(crate) struct Rules {
    all: Vec<Option<Rc<dyn Arrange>>>,
    vacant: Vec<u32>,
    of_node: Vec<OfNode>,
}

// Only in trees with rules, so that the others have nothing for them in their nodes.
#[derive(Clone, Copy)]
struct OfNode {
    place: u32,
    facts: Facts,
}

impl OfNode {
    const NONE: Self = Self {
        place: NONE,
        facts: Facts(0),
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Facts(u8);

impl Facts {
    const FRACTIONS: Self = Self(1);
    const FLEXIBLE: [Self; 2] = [Self(1 << 1), Self(1 << 2)];
    const MOST_IN_FLEXBOX: Self = Self(1 << 3);
    const WIDTH_BY_HEIGHT: Self = Self(1 << 4);
    const UNTOLD_CHILD: Self = Self(1 << 5);

    fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn and_if(self, is_true: bool, other: Self) -> Self {
        if is_true { self.and(other) } else { self }
    }

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    fn for_those_around(self) -> Self {
        Self(self.0 & !Self::UNTOLD_CHILD.0)
    }

    fn inside(self) -> Inside {
        Inside {
            has_fractions: self.has(Self::FRACTIONS),
            has_flexible: Self::FLEXIBLE.map(|axis| self.has(axis)),
            has_most_in_flexbox: self.has(Self::MOST_IN_FLEXBOX),
            has_width_by_height: self.has(Self::WIDTH_BY_HEIGHT),
        }
    }
}

impl Rules {
    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(crate) fn place(&self, node: usize) -> usize {
        self.of_node[node].place as usize
    }

    pub(crate) fn at(&self, place: usize) -> &dyn Arrange {
        let rules = self.all[place].as_deref();
        rules.expect("a node that has rules has a place among them")
    }

    pub(crate) fn get(&self, node: usize) -> Option<&Rc<dyn Arrange>> {
        let place = self.of_node.get(node)?.place;
        self.all.get(place as usize)?.as_ref()
    }

    pub(crate) fn inside(&self, node: usize) -> Inside {
        self.of_node[node].facts.inside()
    }

    pub(crate) fn has_untold(&self, node: usize) -> bool {
        self.of_node[node].facts.has(Facts::UNTOLD_CHILD)
    }

    pub(crate) fn facts(&self, nodes: &[usize]) -> Vec<Facts> {
        if self.is_empty() {
            return Vec::new();
        }
        let of_node = |node: &usize| self.of_node.get(*node).unwrap_or(&OfNode::NONE);
        nodes.iter().map(|node| of_node(node).facts).collect()
    }

    pub(crate) fn places(&self) -> usize {
        self.all.len()
    }

    fn note(&mut self, at: usize, facts: &[Facts]) {
        let of_nodes = facts.iter().map(|facts| OfNode {
            facts: *facts,
            ..OfNode::NONE
        });
        if at == self.of_node.len() {
            self.of_node.extend(of_nodes);
            return;
        }
        for (node, of_node) in (at..).zip(of_nodes) {
            *self.of_node(node) = of_node;
        }
    }

    fn of_node(&mut self, node: usize) -> &mut OfNode {
        if node >= self.of_node.len() {
            self.of_node.resize(node + 1, OfNode::NONE);
        }
        &mut self.of_node[node]
    }

    fn keep(&mut self, node: usize, rules: Rc<dyn Arrange>) {
        let place = if let Some(place) = self.vacant.pop() {
            self.all[place as usize] = Some(rules);
            place
        } else {
            self.all.push(Some(rules));
            self.all.len() as u32 - 1
        };
        self.of_node(node).place = place;
    }

    fn vacate(&mut self, node: usize) -> usize {
        let place = std::mem::replace(&mut self.of_node[node].place, NONE);
        self.all[place as usize] = None;
        self.vacant.push(place);
        place as usize
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.of_node.truncate(len);
        self.of_node.shrink_to_fit();
    }

    pub(crate) fn bytes(&self) -> usize {
        self.all.capacity() * size_of::<Option<Rc<dyn Arrange>>>()
            + self.vacant.capacity() * size_of::<u32>()
            + self.of_node.capacity() * size_of::<OfNode>()
    }
}

impl Tree {
    /// Has a node lay out its children by some rules, or by the ones of flexbox again. One with
    /// content of its own has none to lay out.
    pub fn arrange(&mut self, node: usize, rules: Option<Rc<dyn Arrange>>) {
        self.drop_rules(node);
        let is_first = self.rules.is_empty();
        let rules = rules.filter(|_| !self.nodes[node].measured);
        if let Some(rules) = rules {
            self.rules.keep(node, rules);
            self.nodes[node].ways.add(Marks::RULES);
            self.styles.has_parts_to_note = true;
        }
        let not_noted: Vec<usize> = if is_first {
            (0..self.nodes.len()).collect()
        } else {
            self.children(node).chain([node]).collect()
        };
        for node in not_noted {
            self.note_parts(node);
        }
        self.forget_paddings_in(node);
        let inside: Vec<usize> = self.children(node).collect();
        for child in inside {
            self.leave_row_above(child);
        }
        self.mark_dirty(node);
        self.mark_parent(node);
    }

    pub(crate) fn plant_rules(
        &mut self,
        rules: &[(usize, Rc<dyn Arrange>)],
        facts: &[Facts],
        at: usize,
    ) {
        self.rules.note(at, facts);
        for (place, rules) in rules {
            self.rules.keep(at + place, Rc::clone(rules));
            self.nodes[at + place].ways.add(Marks::RULES);
        }
    }

    /// Returns the rules that a node lays out its children by, if they are not the ones of flexbox.
    pub fn rules(&self, node: usize) -> Option<&Rc<dyn Arrange>> {
        self.rules.get(node)
    }

    pub(crate) fn drop_rules(&mut self, node: usize) {
        if self.nodes[node].ways.take(Marks::RULES) {
            let place = self.rules.vacate(node);
            self.arranged.forget(place);
        }
    }

    #[inline]
    pub(crate) fn drop_node_from_rules(&mut self, node: usize) {
        if self.rules.is_empty() {
            return;
        }
        self.drop_rules(node);
        if let Some(of_node) = self.rules.of_node.get_mut(node) {
            *of_node = OfNode::NONE;
        }
    }

    pub(crate) fn note_turn(&mut self, node: usize) {
        let [row, column] = Facts::FLEXIBLE;
        if let Some(OfNode { facts, .. }) = self.rules.of_node.get_mut(node)
            && facts.has(row.and(column))
        {
            *facts = facts.and(row).and(column);
        }
    }

    // Tells all around a node what they have in them because of it. Only rules ask for that.
    #[inline]
    pub(crate) fn note_parts(&mut self, node: usize) {
        if self.styles.has_parts_to_note {
            self.note_parts_above(node);
        }
    }

    #[inline]
    pub(crate) fn note_parts_of_children(&mut self, node: usize) {
        if !self.styles.has_parts_to_note {
            return;
        }
        let mut child = self.nodes[node].first;
        while child != NONE {
            self.forget_padding(child as usize);
            self.note_parts_above(child as usize);
            child = self.nodes[child as usize].next;
        }
    }

    fn note_parts_above(&mut self, node: usize) {
        self.note_fractions(node);
        let mut above = self.nodes[node].parent;
        if above == NONE || self.rules.is_empty() {
            return;
        }
        if self.nodes[node].covers || self.styles.common(node).hidden {
            let around = &mut self.rules.of_node(above as usize).facts;
            *around = around.and(Facts::UNTOLD_CHILD);
        }
        let facts = self.facts_for(above as usize, node);
        while above != NONE && facts != Facts(0) {
            let around = &mut self.rules.of_node(above as usize).facts;
            let before = *around;
            *around = before.and(facts);
            if *around == before {
                return;
            }
            let around = self.nodes[above as usize];
            if around.has_rules() {
                self.mark_dirty(above as usize);
            }
            above = around.parent;
        }
    }

    fn facts_for(&mut self, parent: usize, node: usize) -> Facts {
        let facts = self.rules.of_node(node).facts.for_those_around();
        let has_most = self.styles.has_most(node) && !self.nodes[parent].has_rules();
        let axis = self.styles.common(parent).direction as usize;
        facts
            .and_if(self.styles.has_parts(node), Facts::FRACTIONS)
            .and_if(self.is_flexible(parent, node), Facts::FLEXIBLE[axis])
            .and_if(has_most, Facts::MOST_IN_FLEXBOX)
            .and_if(self.has_width_by_height(node), Facts::WIDTH_BY_HEIGHT)
    }

    fn is_flexible(&self, parent: usize, node: usize) -> bool {
        let (around, own) = (self.styles.of(parent), self.styles.of(node));
        let keeps_height = around.direction == Axis::Vertical && own.keeps_height_in_column();
        own.grow > 0.0 || own.has_basis() || (around.shrink_of(own) > 0.0 && !keeps_height)
    }

    fn has_width_by_height(&self, node: usize) -> bool {
        let own = self.styles.said_by(node);
        self.rules(node)
            .is_some_and(|rules| !rules.is_as_wide_at_any_height(own))
    }
}
