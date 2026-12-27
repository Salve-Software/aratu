//! What came, moved, changed and left by hand since the last flush, in the scene.

use aratu_scene::Scene;

use crate::host::Host;
use crate::host::dynamic::DeferredWork;
use crate::host::nodes::NodeRef;

use super::Edits;

impl Host {
    pub(super) fn remove_leaving(&mut self, scene: &mut Scene) {
        for node in std::mem::take(&mut self.edits.leaving) {
            if let Some(node) = self.live(node) {
                self.remove(scene, node);
            }
        }
    }

    // What came or moved, each after those that it is in, so that it goes where they are for good.
    pub(super) fn place_put(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        let mut placed = std::mem::take(&mut self.edits.arriving);
        if !self.edits.carried.is_empty() {
            placed.append(&mut self.edits.carried);
            placed.sort_by_cached_key(|it| self.ancestors(Some(it.node)).count());
        }
        for target in placed {
            let Some(node) = self.live(target) else {
                continue;
            };
            let is_new = self.drafts.is_waiting(node);
            let parent = self.nodes.tree.parent(node);
            match parent.filter(|parent| !self.drafts.is_waiting(*parent)) {
                Some(parent) if is_new => self.show_arrived(scene, node, parent, work),
                Some(parent) => self.bring(scene, target, parent),
                None if is_new => {}
                None => self.set_aside(scene, node),
            }
        }
        let Edits { carried, aside, .. } = &mut self.edits;
        carried.retain(|it| aside.holds(it.node));
        self.bring_overlays_back(scene);
    }

    fn bring(&mut self, scene: &mut Scene, target: NodeRef, parent: usize) {
        let node = target.node;
        self.edits.aside.forget(node);
        self.turn_what_comes_back();
        if self.is_aside(node) {
            self.set_shared_elements_aside(node);
        } else {
            self.bring_shared_elements(node);
        }
        self.make_room_in_float(scene, parent);
        self.moves_in_float(parent);
        self.carry(scene, node, self.pane_inside(parent));
        if self.floats.holds(node) != self.floats_by_hand(node) {
            self.edits.floated.push(target);
        }
        self.edits.stacked.push(target);
    }

    pub(super) fn parent_to_stack(&mut self, node: usize) -> Option<usize> {
        let parent = self.nodes.tree.parent(node)?;
        if let Some(overlay) = self.overlay_around(self.pane_inside(parent)) {
            self.floats.note_change_in(overlay);
        }
        let is_apart = self.panes.moved.get(node).is_some() && !self.floats.holds(node);
        let is_last = self.nodes.tree.next_sibling(node).is_none();
        (is_apart && !is_last).then_some(parent)
    }

    fn show_arrived(
        &mut self,
        scene: &mut Scene,
        node: usize,
        parent: usize,
        work: &mut Vec<DeferredWork>,
    ) {
        if !self.floats.is_empty() {
            let inside = self.draft_content(node);
            if inside.has_layers {
                self.make_room_in_float(scene, parent);
            }
            if inside.moves {
                self.moves_in_float(parent);
            }
            self.paint_in_float(parent, inside.paints);
        }
        let pane = if self.masks.holds(node) {
            self.open_shape(scene, parent, node)
        } else {
            self.pane_inside(parent)
        };
        let bindings = self.mount_draft(scene, pane, node, None);
        self.touch(node);
        self.touch(parent);
        self.edits.stacked.push(self.node_ref(node));
        let bind = |(scope, bindings)| DeferredWork::Bind(scope, bindings);
        work.extend(self.by_scope(bindings).into_iter().map(bind));
    }
}
