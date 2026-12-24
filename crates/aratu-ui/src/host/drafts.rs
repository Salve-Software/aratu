//! Elements that were given to a parent. They are in the columns of the host already, and wait there
//! to be mounted with it, so that a screen is never in memory as a tree of descriptions.

use std::cell::RefCell;

use aratu_layout::Style;
use aratu_scene::{Corners, QuadStyle};
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::boxes::BoxLook;
use super::nodes::NodeRef;
use super::{HOST, Host, with};
use crate::element::Element;
use crate::element::access::AccessSpec;
use crate::element::content::Content;
use crate::element::decoration::DecorationSpec;
use crate::element::fields::FieldSpec;
use crate::element::handlers::Handlers;
use crate::element::lists::{EachSpec, ScrollSpec, ShowSpec};
use crate::element::media::Media;
use crate::element::motion::MotionSpec;
use crate::element::props::Prop;
use crate::rich::Span;

thread_local! {
    static ABANDONED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
pub(crate) struct Children {
    ends: Option<[u32; 2]>,
}

impl Children {
    pub(crate) fn push(&mut self, child: &mut Element, field: Option<Box<FieldSpec>>) {
        let ends = self.ends;
        self.ends = Some(with(|host| {
            let node = host.add_draft(child, field);
            let Some([first, last]) = ends else {
                return [node as u32; 2];
            };
            host.nodes.tree.link(last as usize, node);
            [first, node as u32]
        }));
    }

    #[track_caller]
    pub(crate) fn push_node(&mut self, node: NodeRef) {
        let is_free = with(|host| host.is_free_draft(node));
        assert!(is_free, "a node is in one place, and was not shown before");
        let node = node.node;
        let ends = self.ends.map_or([node as u32; 2], |[first, last]| {
            with(|host| host.nodes.tree.link(last as usize, node));
            [first, node as u32]
        });
        self.ends = Some(ends);
    }
}

impl Drop for Children {
    fn drop(&mut self) {
        if let Some([first, _]) = self.ends.take() {
            abandon(first as usize);
        }
    }
}

// A closure that owns an element can be dropped by the host itself, which is in use then.
fn abandon(first: usize) {
    let free = |host: &RefCell<Host>| {
        let host = host.try_borrow_mut();
        host.map(|mut host| host.free_linked_drafts(first)).is_ok()
    };
    if HOST.try_with(free) == Ok(false) {
        ABANDONED.with_borrow_mut(|nodes| nodes.push(first));
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct DraftState {
    is_waiting: bool,
    pub(super) has_box: bool,
    is_plain: bool,
    is_by_hand: bool,
}

pub(super) struct RareParts {
    pub(super) is_over_app: bool,
    pub(super) floating: Option<Content>,
    pub(super) only_fades: bool,
    pub(super) rounding: (f32, Corners),
    pub(super) outer_border: Option<QuadStyle>,
    pub(super) decoration: Option<Box<DecorationSpec>>,
    pub(super) handlers: Option<Box<Handlers>>,
    pub(super) motion: Option<Box<MotionSpec>>,
    pub(super) access: Option<Box<AccessSpec>>,
    pub(super) media: Option<Box<Media>>,
    pub(super) scroll: Option<Box<ScrollSpec>>,
    pub(super) show: Option<Box<ShowSpec>>,
    pub(super) each: Option<EachSpec>,
    pub(super) field: Option<Box<FieldSpec>>,
    pub(super) spans: Option<Box<Prop<Vec<Span>>>>,
}

impl Element {
    fn is_plain(&self) -> bool {
        let is_dynamic = self.scroll.is_some() || self.show.is_some() || self.each.is_some();
        !is_dynamic
            && !self.is_over_app
            && !self.floats
            && self.decoration.is_none()
            && self.handlers.is_none()
            && self.motion.is_none()
            && self.access.is_none()
            && self.media.is_none()
    }
}

#[derive(Default)]
pub(super) struct Drafts {
    pub(super) states: Vec<DraftState>,
    rare: FxHashMap<usize, Box<RareParts>>,
    bindings: Vec<(usize, Binding)>,
}

impl Drafts {
    pub(super) fn is_empty(&self) -> bool {
        !self.states.iter().any(|state| state.is_waiting)
    }

    pub(super) fn is_waiting(&self, node: usize) -> bool {
        self.states[node].is_waiting
    }

    pub(super) fn is_by_hand(&self, node: usize) -> bool {
        self.states[node].is_by_hand
    }

    pub(super) fn hold_by_hand(&mut self, node: usize) {
        self.states[node].is_by_hand = true;
    }

    pub(super) fn give_box(&mut self, node: usize, is_seen: bool) {
        self.states[node].has_box |= is_seen;
    }

    pub(super) fn has_children_of_its_own(&self, node: usize) -> bool {
        let is_plain = self.states[node].is_plain;
        let rare = self.rare.get(&node).filter(|_| !is_plain);
        rare.is_some_and(|rare| {
            let is_list = rare
                .scroll
                .as_ref()
                .is_some_and(|scroll| scroll.rows.is_some());
            is_list || rare.show.is_some() || rare.each.is_some() || rare.field.is_some()
        })
    }

    pub(super) fn bind(&mut self, node: usize, binding: Option<Binding>) {
        self.bindings.extend(binding.map(|binding| (node, binding)));
    }

    pub(super) fn take(&mut self, node: usize) -> (DraftState, Option<Box<RareParts>>) {
        let state = self.states[node];
        self.states[node] = DraftState {
            is_by_hand: state.is_by_hand,
            ..DraftState::default()
        };
        let rare = (!state.is_plain).then(|| self.rare.remove(&node)).flatten();
        (state, rare)
    }

    pub(super) fn take_mounted_bindings(&mut self) -> Vec<Binding> {
        let states = &self.states;
        let is_mounted = |(node, _): &mut (usize, Binding)| !states[*node].is_waiting;
        let mounted = self.bindings.extract_if(.., is_mounted);
        mounted.map(|(_, binding)| binding).collect()
    }
}

impl Element {
    pub(crate) fn into_draft(mut self) -> usize {
        let field = self.extract_field();
        with(|host| host.add_draft(&mut self, field))
    }
}

impl Host {
    pub(super) fn add_draft(
        &mut self,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> usize {
        let node = self.alloc(QuadStyle::default());
        self.write_draft(node, element, field);
        node
    }

    pub(super) fn write_draft(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) {
        let is_hit = field.is_some() || element.needs_hit_area();
        let floats = element.floats && !element.is_over_app;
        let floating = floats.then(|| element.content());
        let only_fades = floating.is_none() && element.only_fades();
        self.nodes.sources[node] = element.source;
        self.nodes.noted[node] =
            field.is_some() || element.decoration.is_some() || element.has_rare_properties();
        let is_plain = field.is_none() && element.is_plain();
        let look = BoxLook::take_from(element, is_hit);
        self.boxes.styles[node] = look.style;
        let drafts = &mut self.drafts;
        let gradient = look.gradient.map(|read| Binding::Gradient(node, read));
        drafts.bind(node, gradient);
        drafts.bind(node, look.fill.map(|read| Binding::Fill(node, read)));
        drafts.bind(node, look.border.map(|read| Binding::Border(node, read)));
        for update in element.layout_updates.drain(..) {
            drafts.bind(node, Some(Binding::Layout(node, update)));
        }
        let tree = &mut self.nodes.tree;
        tree.insert(node, element.layout, element.text.is_some());
        let text = element.text.take();
        if text.is_none()
            && let Some(ends) = element.children.ends.take()
        {
            tree.adopt(node, ends.map(|end| end as usize));
        }
        let spans = text.and_then(|text| self.shape_label(node, text));
        let is_plain = is_plain && spans.is_none();
        if !is_plain {
            let rare = RareParts {
                is_over_app: element.is_over_app,
                floating,
                only_fades,
                rounding: element.rounding,
                outer_border: look.outer_border,
                decoration: look.decoration,
                handlers: element.handlers.take(),
                motion: element.motion.take(),
                access: element.access.take(),
                media: element.media.take(),
                scroll: element.scroll.take(),
                show: element.show.take(),
                each: element.each.take(),
                field,
                spans,
            };
            self.drafts.rare.insert(node, Box::new(rare));
        }
        self.drafts.states[node] = DraftState {
            is_waiting: true,
            has_box: look.has_box,
            is_plain,
            is_by_hand: false,
        };
    }

    fn is_free_draft(&self, node: NodeRef) -> bool {
        self.is_alive(node)
            && self.drafts.is_waiting(node.node)
            && self.nodes.tree.parent(node.node).is_none()
    }

    pub(super) fn restyle_draft(&mut self, node: usize, change: impl FnOnce(&mut Style)) {
        let mut style = *self.nodes.tree.style(node);
        change(&mut style);
        self.nodes.tree.restyle(node, style);
    }

    pub(super) fn free_linked_drafts(&mut self, first: usize) {
        let mut pending = Vec::new();
        let mut next = Some(first);
        while let Some(root) = next {
            next = self.nodes.tree.next_sibling(root);
            pending.push(root);
        }
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            drop(self.drafts.take(node));
            self.free_label(node);
            self.nodes.noted[node] = false;
            self.free(node);
        }
        let states = &self.drafts.states;
        self.drafts
            .bindings
            .retain(|(node, _)| states[*node].is_waiting);
    }

    pub(super) fn take_drafts_from(&mut self, old: &mut Self) {
        self.nodes = std::mem::take(&mut old.nodes);
        self.drafts = std::mem::take(&mut old.drafts);
        self.edits.scopes = std::mem::take(&mut old.edits.scopes);
        (self.edits.scopes).retain(|node, _| self.drafts.is_waiting(*node));
        self.boxes.styles = std::mem::take(&mut old.boxes.styles);
        self.labels.all = std::mem::take(&mut old.labels.all);
        self.labels.spots = std::mem::take(&mut old.labels.spots);
        self.labels.free = std::mem::take(&mut old.labels.free);
        self.labels.of_node = std::mem::take(&mut old.labels.of_node);
        let count = self.nodes.frames.len();
        self.boxes.quads.resize(count, None);
        self.pictures.of_node.resize(count, None);
        self.panes.of_node.resize(count, None);
        self.panes.moved.resize(count, None);
        self.nodes.free.clear();
        for node in (0..count).rev() {
            if !self.drafts.states[node].is_waiting {
                self.free_label(node);
                self.nodes.noted[node] = false;
                self.free(node);
            }
        }
    }

    pub(super) fn free_abandoned(&mut self) {
        for first in ABANDONED.take() {
            self.free_linked_drafts(first);
        }
    }
}
