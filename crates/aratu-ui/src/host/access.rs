use aratu_scene::{Rect, Transform};
use aratu_shell::{Access, Role};

use super::{Host, NodeRef, intersection};

/// Where a subtree is drawn: the shift and transform of its pane and the part of the window it
/// shows through.
#[derive(Clone, Copy)]
struct Placement {
    shift: [f32; 2],
    clip: Option<Rect>,
    transform: Transform,
}

impl Host {
    /// What assistive technologies may read, in the order of the tree: texts, buttons named by
    /// the texts inside them, fields, and what the app named or gave a role. Elements with no
    /// size, or cut away by their scroll element, are left out.
    pub(super) fn access_tree(&self) -> Vec<Access> {
        let mut tree = Vec::new();
        if !self.panes.is_empty() && !self.layout_nodes.is_empty() {
            let screen = Placement {
                shift: [0.0, 0.0],
                clip: None,
                transform: Transform::IDENTITY,
            };
            self.visit_access(0, screen, &mut tree);
        }
        tree
    }

    fn visit_access(&self, node: usize, mut placement: Placement, tree: &mut Vec<Access>) {
        let spec = self.access_specs.get(&node);
        if spec.is_some_and(|spec| spec.hidden) || self.parents_free(node) {
            return;
        }
        if let Some(pane) = self.moved_of[node] {
            if self.panes[pane].fade <= 0.0 {
                return;
            }
            placement = self.placement(pane);
        }
        let frame = self.frames[node];
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        let [x, y] = placement.shift;
        let shown = placement
            .transform
            .bounds(frame.at(frame.x + x, frame.y + y));
        if placement.clip.is_some_and(|clip| {
            intersection(shown, clip).w <= 0.0 || intersection(shown, clip).h <= 0.0
        }) {
            return;
        }
        let role = spec
            .and_then(|spec| spec.role)
            .or_else(|| self.natural_role(node));
        let label = spec.and_then(|spec| spec.label.clone());
        if let Some(role) = role {
            let (label, value) = match role {
                Role::TextField => {
                    let field = self.fields.get(&node);
                    let placeholder = field.map(|field| field.placeholder().to_owned());
                    let text = field.map(|field| field.readable());
                    (
                        label.or(placeholder).unwrap_or_default(),
                        text.unwrap_or_default(),
                    )
                }
                _ => (
                    label.unwrap_or_else(|| self.texts_inside(node)),
                    String::new(),
                ),
            };
            if !label.is_empty() || role == Role::TextField {
                tree.push(Access {
                    id: self.node_ref(node).id(),
                    frame: [shown.x, shown.y, shown.w, shown.h],
                    role,
                    label,
                    value,
                });
            }
            return;
        }
        if let Some(pane) = self.pane_of[node] {
            placement = self.placement(pane);
        }
        let mut next = self.first_child[node];
        while let Some(child) = next {
            self.visit_access(child, placement, tree);
            next = self.next_sibling[child];
        }
    }

    fn placement(&self, pane: usize) -> Placement {
        let pane = &self.panes[pane];
        Placement {
            shift: pane.shift,
            clip: pane.clip,
            transform: pane.transform,
        }
    }

    /// A node whose slot was freed: removed nodes have no parent and are not the root.
    fn parents_free(&self, node: usize) -> bool {
        node != 0 && self.parents[node].is_none()
    }

    fn natural_role(&self, node: usize) -> Option<Role> {
        if self.fields.contains_key(&node) {
            Some(Role::TextField)
        } else if self.taps.contains_key(&node) {
            Some(Role::Button)
        } else if self.label_of[node].is_some() {
            Some(Role::Text)
        } else {
            None
        }
    }

    /// The texts in a subtree, in order, joined as one name.
    fn texts_inside(&self, node: usize) -> String {
        let mut texts = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if let Some(label) = self.label_of[at].and_then(|label| self.labels[label].as_ref())
                && !label.content.is_empty()
            {
                texts.push(label.content.clone());
            }
            let first = pending.len();
            let mut next = self.first_child[at];
            while let Some(child) = next {
                pending.push(child);
                next = self.next_sibling[child];
            }
            pending[first..].reverse();
        }
        texts.join(", ")
    }

    /// Does what a tap on the element would, or focuses it when it is a field. `true` when a
    /// tap handler is left to run outside the host.
    pub(super) fn activate(&mut self, target: NodeRef) -> bool {
        let node = target.node;
        if !self.holds(target) || self.parents_free(node) {
            return false;
        }
        if self.fields.contains_key(&node) {
            self.focus_field(node);
            return false;
        }
        self.taps.contains_key(&node)
    }
}
