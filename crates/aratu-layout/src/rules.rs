//! Which nodes lay out their children by rules of their own, and what is in them that rules ask for.

use std::rc::Rc;

use crate::Tree;
use crate::arrange::{Arrange, Inside};
use crate::tree::{NONE, Node};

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
    inside: Inside,
}

impl OfNode {
    const NONE: Self = Self {
        place: NONE,
        inside: Inside {
            has_fractions: false,
            has_flexible: [false; 2],
            has_most_in_flexbox: false,
        },
    };
}

impl Rules {
    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(crate) fn place(&self, node: usize) -> usize {
        self.of_node[node].place as usize
    }

    pub(crate) fn of(&self, node: usize) -> &dyn Arrange {
        let rules = self.all[self.place(node)].as_deref();
        rules.expect("a node that has rules has a place among them")
    }

    pub(crate) fn get(&self, node: usize) -> Option<&Rc<dyn Arrange>> {
        let place = self.of_node.get(node)?.place;
        self.all.get(place as usize)?.as_ref()
    }

    pub(crate) fn inside(&self, node: usize) -> Inside {
        self.of_node[node].inside
    }

    pub(crate) fn insides(&self, nodes: &[usize]) -> Vec<Inside> {
        if self.is_empty() {
            return Vec::new();
        }
        let of_node = |node: &usize| self.of_node.get(*node).unwrap_or(&OfNode::NONE);
        nodes.iter().map(|node| of_node(node).inside).collect()
    }

    fn of_node(&mut self, node: usize) -> &mut OfNode {
        if node >= self.of_node.len() {
            self.of_node.resize(node + 1, OfNode::NONE);
        }
        &mut self.of_node[node]
    }

    fn keep(&mut self, node: usize, rules: Rc<dyn Arrange>) {
        let place = self.vacant.pop().unwrap_or_else(|| {
            self.all.push(None);
            self.all.len() as u32 - 1
        });
        self.all[place as usize] = Some(rules);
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
            self.nodes[node].has_rules = true;
        }
        let not_noted: Vec<usize> = if is_first {
            (0..self.nodes.len()).collect()
        } else {
            self.children(node).collect()
        };
        for node in not_noted {
            self.note_parts(node);
        }
        self.mark_dirty(node);
        self.mark_parent(node);
    }

    pub(crate) fn plant_rules(
        &mut self,
        rules: &[(usize, Rc<dyn Arrange>)],
        insides: &[Inside],
        at: usize,
    ) {
        for (place, inside) in insides.iter().copied().enumerate() {
            *self.rules.of_node(at + place) = OfNode {
                inside,
                ..OfNode::NONE
            };
        }
        for (place, rules) in rules {
            self.rules.keep(at + place, rules.clone());
            self.nodes[at + place].has_rules = true;
        }
    }

    /// Returns the rules that a node lays out its children by, if they are not the ones of flexbox.
    pub fn rules(&self, node: usize) -> Option<&Rc<dyn Arrange>> {
        self.rules.get(node)
    }

    pub(crate) fn drop_rules(&mut self, node: usize) {
        if std::mem::take(&mut self.nodes[node].has_rules) {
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
        if let Some(OfNode { inside, .. }) = self.rules.of_node.get_mut(node)
            && inside.has_flexible != [false; 2]
        {
            inside.has_flexible = [true; 2];
        }
    }

    // Tells all around a node what they have in them because of it. Only rules ask for that.
    #[inline]
    pub(crate) fn note_parts(&mut self, node: usize) {
        if !self.rules.is_empty() {
            self.note_parts_above(node);
        }
    }

    #[inline]
    pub(crate) fn note_parts_of_children(&mut self, node: usize) {
        if self.rules.is_empty() {
            return;
        }
        let mut child = self.nodes[node].first;
        while child != NONE {
            self.note_parts_above(child as usize);
            child = self.nodes[child as usize].next;
        }
    }

    fn note_parts_above(&mut self, node: usize) {
        let mut above = self.nodes[node].parent;
        if above == NONE {
            return;
        }
        let mut inside = self.rules.of_node(node).inside;
        inside.has_fractions |= self.styles.has_parts(node);
        let is_in_flexbox = !self.nodes[above as usize].has_rules;
        inside.has_most_in_flexbox |= is_in_flexbox && self.styles.has_most(node);
        if self.styles.is_flexible(node) {
            let axis = self.styles.common(above as usize).direction;
            inside.has_flexible[axis as usize] = true;
        }
        while above != NONE && inside != Inside::default() {
            let around = &mut self.rules.of_node(above as usize).inside;
            let before = *around;
            around.add(inside);
            if *around == before {
                return;
            }
            let Node {
                parent, has_rules, ..
            } = self.nodes[above as usize];
            if has_rules {
                self.mark_dirty(above as usize);
            }
            above = parent;
        }
    }
}
