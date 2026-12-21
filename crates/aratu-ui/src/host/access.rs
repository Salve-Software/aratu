use aratu_scene::{Rect, Transform};
use aratu_shell::{Access, AccessField, AccessScroll, Role};

use super::{Axis, Host, NodeRef, intersection};

/// Where a subtree is drawn, what it shows through, its row in a list and what scrolls it.
#[derive(Clone, Copy)]
struct Placement {
    shift: [f32; 2],
    clip: Option<Rect>,
    transform: Transform,
    row: u64,
    inside: Option<usize>,
}

/// How much of what shows a turned page leaves behind.
const PAGE: f32 = 0.85;

impl Host {
    /// What assistive technologies may read, in the order of the tree.
    pub(super) fn access(&self) -> Vec<Access> {
        let mut read = Vec::new();
        if !self.panes.is_empty() && !self.layout_nodes.is_empty() {
            let screen = Placement {
                shift: [0.0, 0.0],
                clip: None,
                transform: Transform::IDENTITY,
                row: 0,
                inside: None,
            };
            self.visit_access(0, screen, &mut read);
        }
        read
    }

    fn visit_access(&self, node: usize, mut placement: Placement, read: &mut Vec<Access>) {
        let spec = self.access_specs.get(&node);
        if spec.is_some_and(|spec| spec.hidden) || self.parents_free(node) {
            return;
        }
        if let Some(pane) = self.moved_of[node] {
            if self.panes[pane].fade <= 0.0 {
                return;
            }
            placement = self.placement(pane, placement);
        }
        let frame = self.frames[node];
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        let [x, y] = placement.shift;
        let whole = placement
            .transform
            .bounds(frame.at(frame.x + x, frame.y + y));
        let seen = placement
            .clip
            .map_or(whole, |clip| intersection(whole, clip));
        if seen.w <= 0.0 || seen.h <= 0.0 {
            return;
        }
        let access = |role| Access {
            id: self.node_ref(node).id(),
            row: placement.row,
            frame: [seen.x, seen.y, seen.w, seen.h],
            role,
            label: String::new(),
            value: String::new(),
            field: None,
            scroll: None,
            inside: placement.inside,
        };
        let role = spec
            .and_then(|spec| spec.role)
            .or_else(|| self.natural_role(node));
        if let Some(role) = role {
            let label = spec.and_then(|spec| spec.label.clone());
            let field = self.fields.get(&node);
            let (label, value) = match field.filter(|_| role == Role::TextField) {
                Some(field) => {
                    let label = label.unwrap_or_else(|| field.placeholder().to_owned());
                    (label, field.readable())
                }
                None => (
                    label.unwrap_or_else(|| self.texts_inside(node)),
                    String::new(),
                ),
            };
            if !label.is_empty() || role == Role::TextField {
                read.push(Access {
                    label,
                    value,
                    field: field.map(|field| AccessField {
                        selection: (self.focused == Some(node)).then(|| field.selected_in_utf16()),
                        secure: field.is_secure(),
                        multiline: field.is_multiline(),
                    }),
                    ..access(role)
                });
            }
            return;
        }
        if let Some(index) = self.pane_of[node] {
            let pane = &self.panes[index];
            let mut within = self.placement(index, placement);
            if pane.node.is_some() && pane.extent > 0.0 {
                within.inside = Some(read.len());
                read.push(Access {
                    scroll: Some(AccessScroll {
                        across: pane.axis == Axis::Horizontal,
                        scrolled: pane.scrolled.clamp(0.0, pane.extent),
                        extent: pane.extent,
                    }),
                    ..access(Role::Scroll)
                });
            }
            placement = within;
            if let Some(rows) = &pane.rows {
                let mut rows: Vec<_> = rows
                    .mounted
                    .iter()
                    .map(|row| (row.shows, row.node))
                    .collect();
                rows.sort_unstable();
                let outer = placement.row.wrapping_mul(1_000_003);
                for (index, node) in rows {
                    let row = outer.wrapping_add(index as u64 + 1);
                    self.visit_access(node, Placement { row, ..placement }, read);
                }
                return;
            }
        }
        let mut next = self.first_child[node];
        while let Some(child) = next {
            self.visit_access(child, placement, read);
            next = self.next_sibling[child];
        }
    }

    /// Takes a scroll element most of what it shows on or back.
    pub(super) fn turn_page(&mut self, target: NodeRef, on: bool) {
        let pane = match self.holds(target) && !self.parents_free(target.node) {
            true => self.pane_of[target.node],
            false => None,
        };
        let Some(index) = pane.filter(|pane| self.panes[*pane].node.is_some()) else {
            return;
        };
        let frame = self.frames[target.node];
        let pane = &self.panes[index];
        let page = f64::from(pane.axis.component(frame.w, frame.h) * PAGE);
        let to = if on {
            pane.scrolled + page
        } else {
            pane.scrolled - page
        };
        let to = to.clamp(0.0, pane.extent);
        self.panes[index].momentum.stop();
        self.panes[index].scrolled = to;
        self.scroll_dirty = true;
    }

    /// Scrolls what an element is in, as little as shows it whole, or its start when it is larger.
    pub(super) fn reveal(&mut self, target: NodeRef) {
        if !self.holds(target) || self.parents_free(target.node) {
            return;
        }
        self.reveal_in(self.pane_around(target.node), self.frames[target.node]);
    }

    /// The pane an element is drawn in, which is its own when it moves by itself.
    pub(super) fn pane_around(&self, node: usize) -> usize {
        let outward = |node: &usize| self.parents[*node];
        let around = std::iter::successors(outward(&node), outward)
            .find_map(|node| self.pane_of[node].or(self.moved_of[node]));
        self.moved_of[node].or(around).unwrap_or(0)
    }

    fn placement(&self, pane: usize, around: Placement) -> Placement {
        let pane = &self.panes[pane];
        Placement {
            shift: pane.shift,
            clip: pane.clip,
            transform: pane.transform,
            ..around
        }
    }

    /// A node whose slot was freed: removed nodes have no parent and are not the root.
    pub(super) fn parents_free(&self, node: usize) -> bool {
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

    /// Taps the element or focuses its field; `true` when a handler is left to run outside.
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
