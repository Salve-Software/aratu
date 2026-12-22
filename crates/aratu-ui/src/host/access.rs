use aratu_layout::Axis;
use aratu_reactive::untrack;
use aratu_scene::{Rect, Transform};
use aratu_shell::{Access, AccessAction, AccessField, AccessScroll, AccessState, Role};
use rustc_hash::FxHashMap;

use super::fields::field::Field;
use super::flush::intersection;
use super::focus_ring::FocusRing;
use super::gestures::handlers::tap;
use super::links::{LinkRef, tap_link};
use super::nodes::NodeRef;
use super::text_input::apply_outcome;
use super::{Host, gestures, with};
use crate::element::access::AccessSpec;
use crate::rich::OBJECT;

#[derive(Clone, Copy)]
struct AccessContext {
    offset: [f32; 2],
    clip: Option<Rect>,
    transform: Transform,
    row: u64,
    index: Option<u32>,
    scroller: Option<usize>,
}

const PAGE_FRACTION: f32 = 0.85;

#[derive(Default)]
pub(super) struct AccessibilityState {
    pub(super) specs: FxHashMap<usize, AccessSpec>,
    pub(super) focus_ring: FocusRing,
    pub(super) screen_changed: bool,
}

impl Host {
    pub(super) fn access_elements(&self) -> Vec<Access> {
        let mut read = Vec::new();
        if !self.panes.all.is_empty() && !self.nodes.frames.is_empty() {
            let screen = AccessContext {
                offset: [0.0, 0.0],
                clip: None,
                transform: Transform::IDENTITY,
                row: 0,
                index: None,
                scroller: None,
            };
            self.collect_access(0, screen, &mut read);
        }
        read
    }

    fn collect_access(&self, node: usize, mut placement: AccessContext, read: &mut Vec<Access>) {
        let spec = self.accessibility.specs.get(&node);
        if spec.is_some_and(|spec| spec.hidden) || self.is_removed(node) {
            return;
        }
        if let Some(pane) = self.panes.moved[node] {
            if self.panes[pane].total_opacity <= 0.0 {
                return;
            }
            placement = self.placement(pane, placement);
        }
        let frame = self.nodes.frames[node];
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return;
        }
        let [x, y] = placement.offset;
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
            scroller: placement.scroller,
            state: AccessState::default(),
            index: placement.index,
        };
        let role = spec
            .and_then(|spec| spec.role)
            .or_else(|| self.default_role(node));
        if let Some(role) = role {
            let label = spec.and_then(|spec| spec.label.clone());
            let field = self
                .fields
                .by_node
                .get(&node)
                .filter(|field| field.is_editable());
            let (label, value) = match field.filter(|_| role == Role::TextField) {
                Some(field) => {
                    let label = label.unwrap_or_else(|| field.placeholder().to_owned());
                    (label, field.masked_text())
                }
                None => (
                    label.unwrap_or_else(|| self.inner_text(node)),
                    spec.and_then(|spec| spec.value.as_ref())
                        .map_or_else(String::new, untrack),
                ),
            };
            if !label.is_empty() || matches!(role, Role::TextField | Role::NativeView(_)) {
                read.push(Access {
                    label,
                    value,
                    field: field.map(|field| AccessField {
                        selection: (self.fields.focused == Some(node))
                            .then(|| field.selection_in_utf16()),
                        secure: field.is_secure(),
                        multiline: field.is_multiline(),
                    }),
                    state: self.access_state(node),
                    ..access(role)
                });
            }
            for (link, around, words) in self.links_of(node) {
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
                within.scroller = Some(read.len());
                read.push(Access {
                    scroll: Some(AccessScroll {
                        horizontal: pane.axis == Axis::Horizontal,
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
                let mounted = rows.mounted.iter().map(|row| (row.shown_index, row.node));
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
                    let placed = AccessContext {
                        row,
                        index,
                        ..placement
                    };
                    self.collect_access(node, placed, read);
                }
                return;
            }
        }
        for child in self.nodes.tree.children(node) {
            self.collect_access(child, placement, read);
        }
    }

    pub(super) fn scroll_page(&mut self, target: NodeRef, on: bool) {
        let pane = match self.is_alive(target) && !self.is_removed(target.node) {
            true => self.panes.of_node[target.node],
            false => None,
        };
        let Some(index) = pane.filter(|pane| self.panes[*pane].node.is_some()) else {
            return;
        };
        let frame = self.nodes.frames[target.node];
        let pane = &self.panes[index];
        let page = f64::from(pane.axis.component(frame.w, frame.h) * PAGE_FRACTION);
        let to = if on {
            pane.scrolled + page
        } else {
            pane.scrolled - page
        };
        let to = to.clamp(0.0, pane.extent);
        self.panes[index].momentum.stop();
        self.panes[index].scrolled = to;
        self.pending.scroll = true;
    }

    pub(super) fn reveal(&mut self, target: NodeRef) {
        if !self.is_alive(target) || self.is_removed(target.node) {
            return;
        }
        self.reveal_rect(self.pane_of(target.node), self.nodes.frames[target.node]);
    }

    pub(super) fn pane_of(&self, node: usize) -> usize {
        let outward = |node: &usize| self.nodes.tree.parent(*node);
        let around = std::iter::successors(outward(&node), outward)
            .find_map(|node| self.panes.of_node[node].or(self.panes.moved[node]));
        self.panes.moved[node].or(around).unwrap_or(0)
    }

    fn placement(&self, pane: usize, around: AccessContext) -> AccessContext {
        let pane = &self.panes[pane];
        AccessContext {
            offset: pane.origin,
            clip: pane.clip,
            transform: pane.transform,
            ..around
        }
    }

    pub(super) fn is_removed(&self, node: usize) -> bool {
        node != 0 && self.nodes.tree.parent(node).is_none()
    }

    fn access_state(&self, node: usize) -> AccessState {
        let spec = self.accessibility.specs.get(&node);
        let read =
            |of: fn(&AccessSpec) -> Option<&dyn Fn() -> bool>| spec.and_then(of).map(untrack);
        AccessState {
            checked: read(|spec| spec.checked.as_deref()),
            disabled: read(|spec| spec.disabled.as_deref()).unwrap_or(false),
            selected: read(|spec| spec.selected.as_deref()).unwrap_or(false),
            adjustable: self.handlers.steps.contains_key(&node),
        }
    }

    pub(super) fn is_disabled(&self, node: usize) -> bool {
        let spec = self.accessibility.specs.get(&node);
        spec.and_then(|spec| spec.disabled.as_ref())
            .is_some_and(untrack)
    }

    fn default_role(&self, node: usize) -> Option<Role> {
        let field = self.fields.by_node.get(&node);
        if let Some(number) = self.native_views.number(node) {
            Some(Role::NativeView(number))
        } else if field.is_some_and(Field::is_editable) {
            Some(Role::TextField)
        } else if self.handlers.taps.contains_key(&node) || self.handlers.steps.contains_key(&node)
        {
            Some(Role::Button)
        } else if field.is_some() || self.labels.of_node[node].is_some() {
            Some(Role::Text)
        } else {
            None
        }
    }

    fn inner_text(&self, node: usize) -> String {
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

    pub(super) fn activate(&mut self, target: NodeRef) -> bool {
        let node = target.node;
        if !self.is_alive(target) || self.is_removed(node) {
            return false;
        }
        if let Some(field) = self.fields.by_node.get(&node) {
            if field.is_editable() {
                self.focus_field(node);
            }
            return false;
        }
        self.handlers.taps.contains_key(&node) && !self.is_disabled(node)
    }
}

pub(crate) fn elements() -> Vec<Access> {
    with(|host| host.access_elements())
}

pub(crate) fn perform(id: u64, action: AccessAction) {
    let (target, link) = LinkRef::from_id(id);
    match action {
        AccessAction::Activate if link.is_some() => link.into_iter().for_each(tap_link),
        AccessAction::Activate => {
            if with(|host| host.activate(target)) {
                tap(target);
            }
        }
        AccessAction::ScrollBackward => with(|host| host.scroll_page(target, false)),
        AccessAction::ScrollForward => with(|host| host.scroll_page(target, true)),
        AccessAction::Reveal => with(|host| host.reveal(target)),
        AccessAction::Adjust(up) => {
            if with(|host| host.is_alive(target) && !host.is_disabled(target.node)) {
                gestures::handlers::call(target, |host| &mut host.handlers.steps, |step| step(up));
            }
        }
        AccessAction::SetFocusRing { color, width } => {
            with(|host| host.set_focus_ring(target, color, width))
        }
        AccessAction::SetText(text) => {
            let edited = with(|host| host.replace_text(target, &text));
            apply_outcome(edited);
        }
    }
}

pub(crate) fn announce_screen() {
    with(|host| host.accessibility.screen_changed = true);
}

pub(crate) fn take_screen_change() -> bool {
    with(|host| std::mem::take(&mut host.accessibility.screen_changed))
}
