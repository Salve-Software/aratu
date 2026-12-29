//! What `overlay` shows over the whole app. It has a layout root of its own, as large as the window.

use aratu_layout::{Axis, Length, Side, Style};
use aratu_scene::{QuadStyle, Scene};
use rustc_hash::FxHashMap;

use super::Host;

#[derive(Default)]
pub(super) struct AppOverlays {
    root: Option<OverlayRoot>,
    by_owner: FxHashMap<usize, Vec<usize>>,
    owner_of: FxHashMap<usize, usize>,
}

#[derive(Clone, Copy)]
pub(super) struct OverlayRoot {
    pub(super) node: usize,
    pub(super) pane: usize,
}

impl AppOverlays {
    pub(super) fn root(&self) -> Option<OverlayRoot> {
        self.root
    }

    pub(super) fn root_node(&self) -> Option<usize> {
        self.root.map(|root| root.node)
    }

    pub(super) fn owner(&self, overlay: usize) -> Option<usize> {
        if self.owner_of.is_empty() {
            return None;
        }
        self.owner_of.get(&overlay).copied()
    }

    // For one that goes before what it belongs to.
    pub(super) fn disown(&mut self, overlay: usize) {
        if self.owner_of.is_empty() {
            return;
        }
        let Some(owner) = self.owner_of.remove(&overlay) else {
            return;
        };
        let Some(owned) = self.by_owner.get_mut(&owner) else {
            return;
        };
        owned.retain(|node| *node != overlay);
        if owned.is_empty() {
            self.by_owner.remove(&owner);
        }
    }

    fn take_owned_by(&mut self, owner: usize) -> Vec<usize> {
        let owned = self.by_owner.remove(&owner).unwrap_or_default();
        for overlay in &owned {
            self.owner_of.remove(overlay);
        }
        owned
    }

    pub(super) fn owners(&self) -> Vec<usize> {
        self.by_owner.keys().copied().collect()
    }

    pub(super) fn owned_by(&self, owner: usize) -> &[usize] {
        if self.by_owner.is_empty() {
            return &[];
        }
        self.by_owner.get(&owner).map_or(&[], Vec::as_slice)
    }

    pub(super) fn is_pane(&self, pane: usize) -> bool {
        self.root.is_some_and(|root| root.pane == pane)
    }
}

impl Host {
    pub(super) fn overlay_root(&mut self, scene: &mut Scene) -> OverlayRoot {
        if let Some(root) = self.overlays.root {
            return root;
        }
        let node = self.alloc(QuadStyle::default());
        let mut style = Style::new(Axis::Vertical);
        style.set(Side::Width, Length::Fraction(1.0));
        style.set(Side::Height, Length::Fraction(1.0));
        self.nodes.tree.insert(node, style, false);
        let pane = self.open_pane_over_all(scene);
        let root = OverlayRoot { node, pane };
        self.overlays.root = Some(root);
        root
    }

    pub(super) fn is_over_app(&self, node: usize) -> bool {
        let rare = self.drafts.rare(node);
        rare.is_some_and(|rare| rare.is_over_app) || self.overlays.owner(node).is_some()
    }

    pub(super) fn own_overlay(&mut self, owner: usize, overlay: usize) {
        let owned = self.overlays.by_owner.entry(owner).or_default();
        owned.push(overlay);
        self.overlays.owner_of.insert(overlay, owner);
        self.nodes.noted[owner] = true;
    }

    // What opens last goes over the others.
    pub(super) fn raise_overlay(&mut self, scene: &mut Scene, overlay: usize) {
        let Some(root) = self.overlays.root else {
            return;
        };
        let tree = &mut self.nodes.tree;
        let is_shown_there = tree.parent(overlay) == Some(root.node);
        if is_shown_there && tree.next_sibling(overlay).is_some() {
            tree.detach(overlay);
            tree.append(root.node, overlay);
            self.carry(scene, overlay, root.pane);
        }
    }

    pub(super) fn take_overlays(&mut self, owner: usize) -> Vec<usize> {
        let overlays = self.overlays.take_owned_by(owner);
        for overlay in &overlays {
            self.nodes.tree.detach(*overlay);
        }
        overlays
    }

    pub(super) fn modal_node(&self) -> Option<usize> {
        let root = self.overlays.root_node()?;
        let overlays = self.nodes.tree.children(root);
        let contents = overlays.flat_map(|overlay| self.nodes.tree.children(overlay));
        contents.filter(|node| self.is_modal(*node)).last()
    }

    pub(super) fn is_modal(&self, node: usize) -> bool {
        let spec = self.accessibility.specs.get(&node);
        spec.is_some_and(|spec| spec.is_modal)
    }
}
