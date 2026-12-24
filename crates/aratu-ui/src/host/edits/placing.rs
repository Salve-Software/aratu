//! What came, moved, changed and left by hand since the last flush, in the scene.

use aratu_reactive::Scope;
use aratu_scene::Scene;

use crate::host::Host;
use crate::host::bindings::Binding;
use crate::host::dynamic::DeferredWork;
use crate::host::nodes::{NodeRef, ROOT};

impl Host {
    pub(super) fn remove_leaving(&mut self, scene: &mut Scene) {
        for node in std::mem::take(&mut self.edits.leaving) {
            if let Some(node) = self.live(node) {
                self.remove(scene, node);
            }
        }
    }

    pub(super) fn is_attached(&self, node: usize) -> bool {
        let last = self.ancestors(Some(node)).last();
        last == Some(ROOT) || last == self.overlays.root_node()
    }

    fn expect_to_leave(&self, target: NodeRef) -> bool {
        let outermost = self.ancestors(Some(target.node)).last();
        let is_never_shown = outermost.is_some_and(|node| self.drafts.is_waiting(node));
        assert!(
            !is_never_shown || self.drafts.is_waiting(target.node),
            "an element on the screen went into one that is not: put what it went into there too"
        );
        false
    }

    // What came or moved, each after those that it is in, so that it goes where they are for good.
    pub(super) fn place_put(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        let mut placed = std::mem::take(&mut self.edits.arriving);
        if !self.edits.carried.is_empty() {
            placed.append(&mut self.edits.carried);
            placed.retain(|it| self.is_attached(it.node) || self.expect_to_leave(*it));
            placed.sort_by_cached_key(|it| self.ancestors(Some(it.node)).count());
        }
        for target in placed {
            let node = self.live(target);
            let place = node.and_then(|node| Some((node, self.nodes.tree.parent(node)?)));
            let Some((node, parent)) = place else {
                continue;
            };
            if self.drafts.is_waiting(node) {
                self.show_arrived(scene, node, parent, work);
                continue;
            }
            self.make_room_in_float(scene, parent);
            self.moves_in_float(parent);
            self.carry(scene, node, self.pane_inside(parent));
        }
    }

    pub(super) fn parent_to_stack(&mut self, node: usize) -> Option<usize> {
        let parent = self.nodes.tree.parent(node)?;
        if let Some(overlay) = self.overlay_around(self.pane_inside(parent)) {
            self.floats.note_change_in(overlay);
        }
        let is_apart = self.panes.moved[node].is_some() && !self.floats.holds(node);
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
        if self.drafts.is_waiting(parent) {
            return;
        }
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
        let pane = self.pane_inside(parent);
        let bindings = self.mount_draft(scene, pane, node, None);
        self.touch(node);
        self.touch(parent);
        self.edits.stacked.push(self.node_ref(node));
        let mut by_scope: Vec<(Scope, Vec<Binding>)> = Vec::new();
        for binding in bindings {
            let of = self.node_of(&binding);
            let scope = match self.holder_of(of) {
                Some(holder) if holder != of => self.scope_of(holder),
                _ => self.own_scope(of),
            };
            match by_scope
                .last_mut()
                .filter(|(last, _)| last.id() == scope.id())
            {
                Some((_, bindings)) => bindings.push(binding),
                None => by_scope.push((scope, vec![binding])),
            }
        }
        let bind = |(scope, bindings)| DeferredWork::Bind(scope, bindings);
        work.extend(by_scope.into_iter().map(bind));
    }
}
