//! What is hidden stays where it was placed last until it shows, so that it costs nothing when what
//! it is in moves. All in it is hidden too, and is placed again with it.

use super::Panes;
use crate::host::Host;
use crate::host::nodes::NodeRef;

impl Host {
    pub(crate) fn stays_hidden(&self, pane: usize) -> bool {
        let is_put_away = self.panes[pane].is_put_away;
        is_put_away && self.opacity_around(pane) * self.panes[pane].shown_opacity() == 0.0
    }

    // Others go by where a shared element is, and the system by where the field that is written in is.
    pub(crate) fn place_needed_while_hidden(&mut self) {
        let field = self.fields.focused;
        let field = field.and_then(|node| self.fields.by_node.get(&node));
        let written_in = field.and_then(|field| self.panes.of_layer.get(field.layer));
        let Panes {
            all, marks, moved, ..
        } = &mut self.panes;
        let shared = self.shared.nodes().filter_map(|node| moved.get(node));
        for mut pane in shared.chain(written_in) {
            while all[pane].place.opacity == 0.0 && marks.need(pane) {
                pane = all[pane].parent;
            }
        }
    }

    pub(crate) fn place_hidden(&mut self, target: NodeRef) {
        if !self.is_there(target) {
            return;
        }
        let is_hidden = |pane: &usize| self.panes[*pane].place.opacity == 0.0;
        let own = Some(self.pane_of(target.node)).filter(is_hidden);
        let outward = |pane: &usize| Some(self.panes[*pane].parent).filter(is_hidden);
        let around: Vec<usize> = std::iter::successors(own, outward).collect();
        self.panes.marks.ask_for_all_in_those_asked();
        for pane in around.into_iter().rev() {
            self.resolve_pane(pane, self.view.2, true);
        }
    }
}
