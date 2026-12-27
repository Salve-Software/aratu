//! What a template holds: the columns of its elements, which are copied to as many slots in a row.

use aratu_layout::Cutting;
use aratu_scene::QuadStyle;
use aratu_text::Paragraph;

use super::Host;
use super::drafts::RareParts;
use super::drafts::state::DraftState;
use super::environment::{UserLetters, current_display_scale, current_letters};
use super::labels::WrittenStyle;
use super::nodes::NodeRef;
use crate::element::source::Source;

pub(crate) struct Mold {
    layout: Cutting,
    parts: Vec<Part>,
    texts: Vec<MoldText>,
    rare: Vec<(usize, RareParts)>,
    laid_out_for: (UserLetters, f32),
}

struct Part {
    style: QuadStyle,
    state: DraftState,
    is_noted: bool,
    source: Source,
}

struct MoldText {
    place: usize,
    paragraph: Paragraph,
    written: WrittenStyle,
}

impl Mold {
    pub(crate) fn count(&self) -> usize {
        self.parts.len()
    }
}

impl Host {
    pub(super) fn mold(&self, root: NodeRef) -> Result<Mold, &'static str> {
        let order = self.nodes.tree.in_order(root.node);
        let (mut parts, mut texts, mut rare) = (Vec::new(), Vec::new(), Vec::new());
        for (place, node) in order.iter().copied().enumerate() {
            if self.drafts.reads(node) {
                return Err("what reads signals");
            }
            if self.masks.holds(node) {
                return Err("a mask");
            }
            if place > 0 && self.drafts.is_by_hand(node) {
                return Err("nodes made before");
            }
            if let Some(own) = self.drafts.rare(node) {
                rare.push((place, own.copied()?));
            }
            if let Some(label) = self
                .labels
                .of_node
                .get(node)
                .and_then(|at| self.labels.all[at].as_ref())
            {
                texts.push(MoldText {
                    place,
                    paragraph: label.paragraph.clone(),
                    written: label.written(),
                });
            }
            parts.push(Part {
                style: self.boxes.styles[node],
                state: self.drafts.states[node].held_by_hand(),
                is_noted: self.nodes.noted[node],
                source: self.nodes.sources[node],
            });
        }
        Ok(Mold {
            layout: self.nodes.tree.cut(&order),
            parts,
            texts,
            rare,
            laid_out_for: (current_letters(), current_display_scale()),
        })
    }

    pub(super) fn copy(&mut self, mold: &mut Mold) -> NodeRef {
        self.restyle_mold(mold);
        let first = self.alloc_run(mold.count());
        self.nodes.tree.plant(&mold.layout, first);
        for (node, part) in (first..).zip(&mold.parts) {
            self.boxes.styles[node] = part.style;
            self.drafts.states[node] = part.state;
            self.nodes.noted[node] = part.is_noted;
            self.nodes.sources[node] = part.source;
        }
        for text in &mold.texts {
            self.copy_label(first + text.place, &text.paragraph, text.written);
        }
        for (place, rare) in &mold.rare {
            if let Ok(rare) = rare.copied() {
                self.give_rare(first + place, rare);
            }
        }
        self.edits.has_nodes = true;
        self.node_ref(first)
    }

    fn restyle_mold(&mut self, mold: &mut Mold) {
        let now = (current_letters(), current_display_scale());
        let is_other = mold.laid_out_for != now;
        let Some(system) = (self.labels.system.as_mut()).filter(|_| is_other) else {
            return;
        };
        mold.laid_out_for = now;
        for text in &mut mold.texts {
            let style = text.written.scaled(text.paragraph.style(), now.0.scale);
            system.restyle(&mut text.paragraph, style);
        }
    }
}
