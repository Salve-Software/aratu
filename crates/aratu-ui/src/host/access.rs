use aratu_layout::Axis;
use aratu_reactive::untrack;
use aratu_scene::{Rect, Transform};
use aratu_shell::{Access, AccessAction, AccessField, AccessScroll, AccessState, Role};
use rustc_hash::FxHashMap;

use super::fields::field::Field;
use super::gestures::listeners::tap;
use super::links::{LinkRef, tap_link};
use super::mark::Mark;
use super::nodes::NodeRef;
use super::placing::intersection;
use super::writing::finish;
use super::{Host, gestures, with};
use crate::element::access::AccessSpec;
use crate::rich::OBJECT;

/// Where a subtree is drawn, what it shows through, its row in a list and where, what scrolls it.
#[derive(Clone, Copy)]
struct Placement {
    shift: [f32; 2],
    clip: Option<Rect>,
    transform: Transform,
    row: u64,
    index: Option<u32>,
    inside: Option<usize>,
}

/// How much of what shows a turned page leaves behind.
const PAGE: f32 = 0.85;

/// What assistive technologies are told that is not in the scene.
#[derive(Default)]
pub(super) struct Reading {
    pub(super) specs: FxHashMap<usize, AccessSpec>,
    pub(super) mark: Mark,
    pub(super) came: bool,
}

impl Host {
    /// What assistive technologies may read, in the order of the tree.
    pub(super) fn access(&self) -> Vec<Access> {
        let mut read = Vec::new();
        if !self.panes.all.is_empty() && !self.nodes.frames.is_empty() {
            let screen = Placement {
                shift: [0.0, 0.0],
                clip: None,
                transform: Transform::IDENTITY,
                row: 0,
                index: None,
                inside: None,
            };
            self.visit_access(0, screen, &mut read);
        }
        read
    }

    fn visit_access(&self, node: usize, mut placement: Placement, read: &mut Vec<Access>) {
        let spec = self.reading.specs.get(&node);
        if spec.is_some_and(|spec| spec.hidden) || self.parents_free(node) {
            return;
        }
        if let Some(pane) = self.panes.moved[node] {
            if self.panes[pane].fade <= 0.0 {
                return;
            }
            placement = self.placement(pane, placement);
        }
        let frame = self.nodes.frames[node];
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
            state: AccessState::default(),
            index: placement.index,
        };
        let role = spec
            .and_then(|spec| spec.role)
            .or_else(|| self.natural_role(node));
        if let Some(role) = role {
            let label = spec.and_then(|spec| spec.label.clone());
            let field = self
                .fields
                .by_node
                .get(&node)
                .filter(|field| field.writes());
            let (label, value) = match field.filter(|_| role == Role::TextField) {
                Some(field) => {
                    let label = label.unwrap_or_else(|| field.placeholder().to_owned());
                    (label, field.readable())
                }
                None => (
                    label.unwrap_or_else(|| self.texts_inside(node)),
                    spec.and_then(|spec| spec.value.as_ref())
                        .map_or_else(String::new, untrack),
                ),
            };
            if !label.is_empty() || matches!(role, Role::TextField | Role::Guest(_)) {
                read.push(Access {
                    label,
                    value,
                    field: field.map(|field| AccessField {
                        selection: (self.fields.focused == Some(node))
                            .then(|| field.selected_in_utf16()),
                        secure: field.is_secure(),
                        multiline: field.is_multiline(),
                    }),
                    state: self.state_of(node),
                    ..access(role)
                });
            }
            for (link, around, words) in self.links_in(node) {
                let around = around.at(around.x + x, around.y + y);
                let seen = intersection(placement.transform.bounds(around), seen);
                if seen.w > 0.0 && seen.h > 0.0 {
                    read.push(Access {
                        id: link.id(),
                        frame: [seen.x, seen.y, seen.w, seen.h],
                        label: words.replace(OBJECT, ""),
                        ..access(Role::Button)
                    });
                }
            }
            return;
        }
        if let Some(index) = self.panes.of_node[node] {
            let pane = &self.panes[index];
            let mut within = self.placement(index, placement);
            if pane.node.is_some() && pane.extent > 0.0 {
                within.inside = Some(read.len());
                read.push(Access {
                    scroll: Some(AccessScroll {
                        across: pane.axis == Axis::Horizontal,
                        scrolled: pane.scrolled.clamp(0.0, pane.extent),
                        extent: pane.extent,
                        rows: pane
                            .rows
                            .as_ref()
                            .map(|rows| u32::try_from(rows.heights.count()).unwrap_or(u32::MAX)),
                    }),
                    ..access(Role::Scroll)
                });
            }
            placement = within;
            if let Some(rows) = &pane.rows {
                let pinned = rows.pinned.iter().map(|pin| (pin.shows, pin.node));
                let mounted = rows.mounted.iter().map(|row| (row.shows, row.node));
                let mut shown: Vec<(usize, usize)> = Vec::new();
                for (index, node) in pinned.chain(mounted) {
                    if let Err(place) = shown.binary_search_by_key(&index, |(index, _)| *index) {
                        shown.insert(place, (index, node));
                    }
                }
                let outer = placement.row.wrapping_mul(1_000_003);
                for (index, node) in shown {
                    let row = outer.wrapping_add(index as u64 + 1);
                    let index = u32::try_from(index).ok();
                    let placed = Placement {
                        row,
                        index,
                        ..placement
                    };
                    self.visit_access(node, placed, read);
                }
                return;
            }
        }
        for child in self.nodes.tree.children(node) {
            self.visit_access(child, placement, read);
        }
    }

    /// Takes a scroll element most of what it shows on or back.
    pub(super) fn turn_page(&mut self, target: NodeRef, on: bool) {
        let pane = match self.holds(target) && !self.parents_free(target.node) {
            true => self.panes.of_node[target.node],
            false => None,
        };
        let Some(index) = pane.filter(|pane| self.panes[*pane].node.is_some()) else {
            return;
        };
        let frame = self.nodes.frames[target.node];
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
        self.due.scroll = true;
    }

    /// Scrolls what an element is in, as little as shows it whole, or its start when it is larger.
    pub(super) fn reveal(&mut self, target: NodeRef) {
        if !self.holds(target) || self.parents_free(target.node) {
            return;
        }
        self.reveal_in(
            self.pane_around(target.node),
            self.nodes.frames[target.node],
        );
    }

    /// The pane an element is drawn in, which is its own when it moves by itself.
    pub(super) fn pane_around(&self, node: usize) -> usize {
        let outward = |node: &usize| self.nodes.tree.parent(*node);
        let around = std::iter::successors(outward(&node), outward)
            .find_map(|node| self.panes.of_node[node].or(self.panes.moved[node]));
        self.panes.moved[node].or(around).unwrap_or(0)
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
        node != 0 && self.nodes.tree.parent(node).is_none()
    }

    /// Whether an element is checked, off, picked or stepped, as its spec and its handlers say.
    fn state_of(&self, node: usize) -> AccessState {
        let spec = self.reading.specs.get(&node);
        let read =
            |of: fn(&AccessSpec) -> Option<&dyn Fn() -> bool>| spec.and_then(of).map(untrack);
        AccessState {
            checked: read(|spec| spec.checked.as_deref()),
            off: read(|spec| spec.off.as_deref()).unwrap_or(false),
            picked: read(|spec| spec.picked.as_deref()).unwrap_or(false),
            steps: self.listeners.steps.contains_key(&node),
        }
    }

    /// Whether an element does nothing for now, as assistive technologies are told.
    pub(super) fn is_off(&self, node: usize) -> bool {
        let spec = self.reading.specs.get(&node);
        spec.and_then(|spec| spec.off.as_ref()).is_some_and(untrack)
    }

    fn natural_role(&self, node: usize) -> Option<Role> {
        let field = self.fields.by_node.get(&node);
        if let Some(number) = self.guests.number(node) {
            Some(Role::Guest(number))
        } else if field.is_some_and(Field::writes) {
            Some(Role::TextField)
        } else if self.listeners.taps.contains_key(&node)
            || self.listeners.steps.contains_key(&node)
        {
            Some(Role::Button)
        } else if field.is_some() || self.labels.of_node[node].is_some() {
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
            if let Some(label) =
                self.labels.of_node[at].and_then(|label| self.labels.all[label].as_ref())
                && !label.content.is_empty()
            {
                texts.push(match label.paragraph.has_spans() {
                    true => label.content.replace(OBJECT, ""),
                    false => label.content.clone(),
                });
            }
            let first = pending.len();
            pending.extend(self.nodes.tree.children(at));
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
        if let Some(field) = self.fields.by_node.get(&node) {
            if field.writes() {
                self.focus_field(node);
            }
            return false;
        }
        self.listeners.taps.contains_key(&node) && !self.is_off(node)
    }
}

/// What assistive technologies may read now.
pub(crate) fn access() -> Vec<Access> {
    with(|host| host.access())
}

/// Does what an assistive technology asks of an element; a tap runs the app's code.
pub(crate) fn assist(id: u64, action: AccessAction) {
    let (target, link) = LinkRef::from_id(id);
    match action {
        AccessAction::Activate if link.is_some() => link.into_iter().for_each(tap_link),
        AccessAction::Activate => {
            if with(|host| host.activate(target)) {
                tap(target);
            }
        }
        AccessAction::PageBack => with(|host| host.turn_page(target, false)),
        AccessAction::PageOn => with(|host| host.turn_page(target, true)),
        AccessAction::Reveal => with(|host| host.reveal(target)),
        AccessAction::Step(up) => {
            if with(|host| host.holds(target) && !host.is_off(target.node)) {
                gestures::listeners::call(
                    target,
                    |host| &mut host.listeners.steps,
                    |step| step(up),
                );
            }
        }
        AccessAction::Mark { color, width } => with(|host| host.mark(target, color, width)),
        AccessAction::Write(text) => {
            let edited = with(|host| host.write_field(target, &text));
            finish(edited);
        }
    }
}

/// Says that another screen came in, for assistive technologies to go to.
pub(crate) fn screen_came() {
    with(|host| host.reading.came = true);
}

/// Whether another screen came in since the last time this was asked.
pub(crate) fn take_screen() -> bool {
    with(|host| std::mem::take(&mut host.reading.came))
}
