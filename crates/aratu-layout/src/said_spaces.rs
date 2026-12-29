//! Paddings and gaps that are fractions, as the few nodes that have any say them. What is around a
//! node pads it, and a node sees to its own gaps.

use crate::Tree;
use crate::style::{Side, SpaceFractions, Spaces, Style};
use crate::styles::Styles;
use crate::tree::{Marks, MeasureCache, NONE, Node};

const PADDINGS: usize = Side::PADDINGS.len();

#[derive(Clone, Copy, Debug)]
pub(crate) struct Said {
    spaces: Spaces,
    fractions: SpaceFractions,
}

impl Said {
    // A fraction of what is not known is nothing.
    fn space(&self, at: usize, whole: f32) -> f32 {
        let said = *{ self.spaces }.at(at);
        if self.fractions.has(at) {
            (said * whole).max(0.0)
        } else {
            said
        }
    }

    fn padding_in(&self, width: f32) -> [f32; 4] {
        std::array::from_fn(|side| self.space(side, width))
    }

    fn gaps_in(&self, inside: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| self.space(PADDINGS + axis, inside[axis]))
    }
}

impl Styles {
    pub(crate) fn has_said_spaces(&self) -> bool {
        !self.said_spaces.is_empty()
    }

    pub(crate) fn keep_said_spaces(&mut self, node: usize, style: &Style) {
        if !style.space_fractions.has_any() {
            return;
        }
        let said = Said {
            spaces: style.spaces,
            fractions: style.space_fractions,
        };
        self.plant_said_spaces(node, said);
    }

    pub(crate) fn plant_said_spaces(&mut self, node: usize, said: Said) {
        let common = self.common(node);
        common.padding.set(said.padding_in(0.0));
        common.gaps.set(said.gaps_in([0.0; 2]));
        self.said_spaces.insert(node, said);
        self.may_mind_height |= said.fractions.has_gaps();
        self.has_parts_to_note = true;
    }

    // A node that says none anymore may have left its own there.
    pub(crate) fn said_spaces_of(&self, node: usize) -> Option<&Said> {
        let rare = self.rare_of(self.common(node))?;
        let has_any = rare.has_padding_fractions() || rare.has_gap_fractions();
        self.said_spaces.get(&node).filter(|_| has_any)
    }

    pub(crate) fn spaces_as_said(&self, node: usize) -> (Spaces, SpaceFractions) {
        if let Some(said) = self.said_spaces_of(node) {
            return (said.spaces, said.fractions);
        }
        let common = self.common(node);
        let (mut padding, gaps) = (common.padding.get(), common.gaps.get());
        if common.stacking.borrows_padding() {
            padding = [0.0; 4];
        }
        (Spaces { padding, gaps }, SpaceFractions::default())
    }

    pub(crate) fn padding_in(&self, node: usize, width: f32) -> Option<[f32; 4]> {
        let said = self.said_spaces_of(node)?;
        said.fractions.has_padding().then(|| said.padding_in(width))
    }

    pub(crate) fn has_gap_fractions(&self, node: usize) -> bool {
        let said = self.said_spaces_of(node);
        said.is_some_and(|said| said.fractions.has_gaps())
    }

    pub(crate) fn resolve_gaps(&self, node: usize, inside: [f32; 2]) {
        if let Some(said) = self.said_spaces_of(node) {
            self.common(node).gaps.set(said.gaps_in(inside));
        }
    }
}

impl Tree {
    pub(crate) fn note_fractions(&mut self, node: usize) {
        let Some(said) = self.styles.said_spaces_of(node) else {
            return;
        };
        let (has_padding, has_gaps) = (said.fractions.has_padding(), said.fractions.has_gaps());
        if has_gaps {
            self.nodes[node].ways.add(Marks::FRACTIONS);
        }
        if has_padding && let Some(around) = self.parent(node) {
            self.nodes[around].ways.add(Marks::FRACTIONS);
        }
    }

    pub(crate) fn forget_padding(&mut self, node: usize) {
        let borrows = self.styles.common(node).stacking.borrows_padding();
        let given = borrows.then_some([0.0; 4]);
        let Some(given) = given.or_else(|| self.styles.padding_in(node, 0.0)) else {
            return;
        };
        if self.styles.common(node).padding.replace(given) == given {
            return;
        }
        let it = &mut self.nodes[node];
        (it.answers, it.laid_in) = (MeasureCache::LOST, Node::NO_SIZE);
        it.marks.add(Marks::REARRANGED);
        self.found.has_rearranged = true;
        if it.has_rules() {
            self.arranged.lose(self.rules.place(node));
        }
    }

    pub(crate) fn forget_paddings_in(&mut self, node: usize) {
        let mut next = self.nodes[node].first;
        while next != NONE {
            self.forget_padding(next as usize);
            next = self.nodes[next as usize].next;
        }
    }
}
