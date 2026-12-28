//! Copies of a part of a tree.

use std::rc::Rc;

use crate::rules::Facts;
use crate::said_spaces::Said;
use crate::styles::{Common, Rare};
use crate::tree::{NONE, Node};
use crate::{Arrange, Tree};

/// Nodes with their links, their styles and their rules, each before those that are in it, to be
/// planted in a tree as many times as wanted.
pub struct Cutting {
    cuts: Vec<Cut>,
    rules: Vec<(usize, Rc<dyn Arrange>)>,
    facts: Vec<Facts>,
    said_spaces: Vec<(usize, Said)>,
}

struct Cut {
    node: Node,
    common: Common,
    rare: Option<Rare>,
}

impl Cutting {
    pub fn len(&self) -> usize {
        self.cuts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty()
    }
}

impl Node {
    fn with_links(self, link: impl Fn(u32) -> u32) -> Self {
        let linked = |other: u32| if other == NONE { NONE } else { link(other) };
        Self {
            parent: linked(self.parent),
            first: linked(self.first),
            last: linked(self.last),
            previous: linked(self.previous),
            next: linked(self.next),
            measured: self.measured,
            ..Self::NEW
        }
    }
}

impl Tree {
    /// Returns a node and all that is in it, each before its children.
    pub fn in_order(&self, root: usize) -> Vec<usize> {
        let (mut order, mut pending) = (Vec::new(), vec![root]);
        while let Some(node) = pending.pop() {
            order.push(node);
            let first = pending.len();
            pending.extend(self.children(node));
            pending[first..].reverse();
        }
        order
    }

    /// Takes a cutting of nodes that are all inside of the first, in the order of `in_order`.
    pub fn cut(&self, order: &[usize]) -> Cutting {
        let mut places = vec![NONE; order.iter().max().map_or(0, |last| last + 1)];
        for (place, node) in order.iter().enumerate() {
            places[*node] = place as u32;
        }
        let place_of = |node: u32| places.get(node as usize).copied().unwrap_or(NONE);
        let cuts = order.iter().map(|node| {
            let common = self.styles.common(*node).clone();
            if common.stacking.borrows_padding() {
                common.padding.set([0.0; 4]);
            }
            Cut {
                node: self.nodes[*node].with_links(place_of),
                rare: self.styles.rare_of(&common).copied(),
                common,
            }
        });
        let rules = order.iter().enumerate().filter_map(|(place, node)| {
            let rules = self.rules.get(*node)?;
            Some((place, rules.clone()))
        });
        let said_spaces = order.iter().enumerate();
        let said_spaces = said_spaces.filter_map(|(place, node)| {
            let said = self.styles.said_spaces_of(*node)?;
            Some((place, *said))
        });
        Cutting {
            cuts: cuts.collect(),
            said_spaces: said_spaces.collect(),
            rules: rules.collect(),
            facts: self.rules.facts(order),
        }
    }

    /// Makes the nodes of a cutting again, in the slots from `at` on.
    pub fn plant(&mut self, cutting: &Cutting, at: usize) {
        self.reach(at + cutting.len());
        for (place, cut) in cutting.cuts.iter().enumerate() {
            self.nodes[at + place] = cut.node.with_links(|link| link + at as u32);
            self.styles.copy(at + place, cut.common.clone(), cut.rare);
        }
        for (place, said) in &cutting.said_spaces {
            self.styles.plant_said_spaces(at + place, *said);
            self.note_fractions(at + place);
        }
        if self.rules.is_empty() || cutting.facts.is_empty() {
            for (place, rules) in &cutting.rules {
                self.arrange(at + place, Some(rules.clone()));
            }
            (at..at + cutting.len()).for_each(|node| self.note_parts(node));
        } else {
            self.plant_rules(&cutting.rules, &cutting.facts, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Axis, Length, Side, Style};

    fn styled(width: f32) -> Style {
        let mut style = Style::new(Axis::Vertical);
        style.set(Side::Width, Length::Points(width));
        if width > 2.0 {
            style.set(Side::MarginTop, Length::Fraction(0.5));
            style.set(Side::PaddingTop, Length::Fraction(0.25));
        }
        style
    }

    #[test]
    fn what_is_planted_is_linked_as_what_was_cut() {
        let mut tree = Tree::new();
        for (node, width) in [(9, 1.0), (4, 2.0), (6, 3.0), (2, 4.0)] {
            tree.insert(node, styled(width), node == 2);
        }
        tree.append(9, 6);
        tree.insert_before(6, 4);
        tree.append(4, 2);
        let order = tree.in_order(9);
        assert_eq!(order, [9, 4, 2, 6]);
        let cutting = tree.cut(&order);
        for at in [10, 14, 10] {
            if tree.nodes.len() > at {
                (at..at + 4).for_each(|node| tree.remove(node));
            }
            tree.plant(&cutting, at);
            assert_eq!(tree.in_order(at), [at, at + 1, at + 2, at + 3]);
            assert_eq!(tree.parent(at + 2), Some(at + 1));
            assert_eq!((tree.parent(at), tree.next_sibling(at + 3)), (None, None));
            for (node, copy) in order.iter().zip(at..) {
                assert_eq!(tree.style(copy), tree.style(*node));
                assert_eq!(tree.nodes[copy].measured, tree.nodes[*node].measured);
            }
        }
    }
}
