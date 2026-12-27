//! Nodes that are in nothing for now, as those of a row that went. They stay as they are, painted
//! where nothing is seen, until they are put in an element or taken out for good.

use aratu_scene::{Rect, Scene};
use rustc_hash::FxHashSet;

use crate::host::nodes::NodeRef;
use crate::host::{Host, culling};

struct AsideOverlay {
    owner: NodeRef,
    overlay: NodeRef,
}

#[derive(Default)]
pub(crate) struct Aside {
    pane: Option<usize>,
    nodes: FxHashSet<usize>,
    overlays: Vec<AsideOverlay>,
}

impl Aside {
    pub(crate) fn is_pane(&self, pane: usize) -> bool {
        self.pane == Some(pane)
    }

    pub(crate) fn pane(&self) -> Option<usize> {
        self.pane
    }

    pub(crate) fn holds(&self, node: usize) -> bool {
        !self.nodes.is_empty() && self.nodes.contains(&node)
    }

    pub(super) fn forget(&mut self, node: usize) {
        self.nodes.remove(&node);
    }
}

impl Host {
    // As `remove`, for what goes by itself: the nodes in it that others hold stay.
    pub(crate) fn remove_around_held(&mut self, scene: &mut Scene, root: usize) {
        for node in self.held_in(root) {
            self.nodes.tree.detach(node);
            if !self.drafts.is_waiting(node) {
                self.set_aside(scene, node);
            }
        }
        self.remove(scene, root);
    }

    pub(crate) fn is_aside(&self, node: usize) -> bool {
        let mut around = self.ancestors(Some(node));
        !self.edits.aside.nodes.is_empty() && around.any(|it| self.edits.aside.holds(it))
    }

    pub(crate) fn held_in(&self, root: usize) -> Vec<usize> {
        if !self.edits.has_nodes {
            return Vec::new();
        }
        let is_draft = self.drafts.is_waiting(root);
        self.outermost(root, |node| {
            self.drafts.is_by_hand(node) || (is_draft && !self.drafts.is_waiting(node))
        })
    }

    pub(super) fn outermost(&self, root: usize, is_one: impl Fn(usize) -> bool) -> Vec<usize> {
        let (mut found, mut pending) = (Vec::new(), vec![root]);
        while let Some(node) = pending.pop() {
            if is_one(node) {
                found.push(node);
                continue;
            }
            pending.extend(self.nodes.tree.children(node));
            pending.extend(self.overlays.owned_by(node));
        }
        found
    }

    pub(super) fn set_aside(&mut self, scene: &mut Scene, node: usize) {
        if !self.edits.aside.nodes.insert(node) {
            return;
        }
        self.set_shared_elements_aside(node);
        let pane = self.pane_aside(scene);
        self.carry(scene, node, pane);
        self.set_overlays_aside(scene, node);
        let focused = self.fields.focused;
        if focused.is_some_and(|field| self.is_within(field, node)) {
            self.leave_field();
        }
        let animated = self.exits.layout_animations.keys().copied();
        let animated: Vec<usize> = animated.filter(|it| self.is_within(*it, node)).collect();
        for it in animated {
            self.reset_layout_animation(it);
        }
        self.stop_what_scrolls_in(pane);
    }

    fn pane_aside(&mut self, scene: &mut Scene) -> usize {
        if let Some(pane) = self.edits.aside.pane {
            return pane;
        }
        let own = self.open_pane_over_all(scene);
        let pane = &mut self.panes[own];
        pane.opacity = 0.0;
        (pane.culls, pane.drawn_area) = (culling::may_cull(), Some(Rect::default()));
        self.edits.aside.pane = Some(own);
        own
    }

    fn stop_what_scrolls_in(&mut self, pane: usize) {
        let scrollers = self.panes.scrollers.iter().copied();
        let inside: Vec<usize> = scrollers.filter(|it| self.is_part_of(*it, pane)).collect();
        for scroller in inside {
            for way in self.panes[scroller].ways_mut() {
                way.momentum.stop();
            }
            self.end_glide(scroller);
            self.cancel_drags_in(scroller);
        }
    }

    fn set_overlays_aside(&mut self, scene: &mut Scene, node: usize) {
        for owner in self.overlays.owners() {
            if self.is_within(owner, node) {
                for overlay in self.overlays.owned_by(owner).to_vec() {
                    self.nodes.tree.detach(overlay);
                    self.set_overlay_aside(scene, [owner, overlay]);
                    self.set_overlays_aside(scene, overlay);
                }
            }
        }
    }

    pub(crate) fn set_overlay_aside(&mut self, scene: &mut Scene, pair: [usize; 2]) -> usize {
        let pane = self.pane_aside(scene);
        let [owner, overlay] = pair.map(|node| self.node_ref(node));
        self.edits
            .aside
            .overlays
            .push(AsideOverlay { owner, overlay });
        if !self.drafts.is_waiting(overlay.node) {
            self.carry(scene, overlay.node, pane);
        }
        pane
    }

    // Those that belong to what is in the app again.
    pub(super) fn bring_overlays_back(&mut self, scene: &mut Scene) {
        if self.edits.aside.overlays.is_empty() {
            return;
        }
        let root = self.overlay_root(scene);
        for it in std::mem::take(&mut self.edits.aside.overlays) {
            let pair = self.live(it.owner).zip(self.live(it.overlay));
            let Some((owner, overlay)) = pair else {
                continue;
            };
            if !self.is_attached(owner) {
                self.edits.aside.overlays.push(it);
                continue;
            }
            self.nodes.tree.append(root.node, overlay);
            self.carry(scene, overlay, root.pane);
            self.turn_what_comes_back();
            self.touch(root.node);
        }
    }
}
