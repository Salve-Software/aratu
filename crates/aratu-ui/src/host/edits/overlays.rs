//! Overlays that are nodes. An overlay leaves the tree once it is shown, so what is put, moved and
//! taken out by hand is an element that takes no room there and has the overlay.

use aratu_layout::Style;

use crate::element::column;
use crate::host::Host;
use crate::host::nodes::NodeRef;

impl Host {
    pub(super) fn hold_place_of(&mut self, overlay: usize) -> usize {
        let mut place = column();
        place.layout = Style {
            hidden: true,
            ..place.layout
        };
        let place = self.add_draft(&mut place, None);
        self.nodes.tree.append(place, overlay);
        self.drafts.hold_by_hand(overlay);
        self.edits.overlays.insert(place, overlay);
        place
    }

    pub(super) fn shown_by(&self, target: NodeRef) -> NodeRef {
        if self.edits.overlays.is_empty() || !self.is_alive(target) {
            return target;
        }
        let overlay = self.edits.overlays.get(&target.node);
        overlay.map_or(target, |overlay| self.node_ref(*overlay))
    }
}
