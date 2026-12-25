//! Elements that were given to a parent. They are in the columns of the host already, and wait there
//! to be mounted with it, so that a screen is never in memory as a tree of descriptions.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_layout::{Arrange, Style};
use aratu_scene::{FreeSlots, QuadStyle, Rgba};
use rustc_hash::FxHashMap;

use super::bindings::{Binding, ColorOf, Pose};
use super::boxes::BoxLook;
use super::edits::poses::Stance;
use super::nodes::NodeRef;
use super::panes::BoxTransform;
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
    pub(crate) fn is_empty(&self) -> bool {
        self.ends.is_none()
    }

    pub(crate) fn take_ends(&mut self) -> Option<[usize; 2]> {
        let ends = self.ends.take()?;
        Some(ends.map(|end| end as usize))
    }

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

    pub(crate) fn push_shape(&mut self, shape: &mut Element) {
        let ends = self.ends.map(|ends| ends.map(|end| end as usize));
        let ends = with(|host| {
            let shape = host.add_draft(shape, None);
            host.hold_shape(shape);
            let Some([mut first, last]) = ends else {
                return [shape; 2];
            };
            if host.masks.holds(first) {
                let next = host.nodes.tree.next_sibling(first);
                host.nodes.tree.detach(first);
                host.free_linked_drafts(first);
                match next {
                    Some(next) => first = next,
                    None => return [shape; 2],
                }
            }
            host.nodes.tree.link(shape, first);
            [shape, last]
        });
        self.ends = Some(ends.map(|end| end as u32));
    }

    pub(crate) fn push_node(&mut self, node: NodeRef) {
        let ends = self.ends;
        let with_node = with(|host| {
            let node = host.promise(node)?;
            let Some([first, last]) = ends else {
                return Some([node as u32; 2]);
            };
            host.nodes.tree.link(last as usize, node);
            Some([first, node as u32])
        });
        self.ends = with_node.or(ends);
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

#[derive(Default)]
pub(super) struct RareParts {
    pub(super) is_over_app: bool,
    pub(super) floating: Option<Content>,
    pub(super) only_fades: bool,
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

impl DraftState {
    pub(super) fn held_by_hand(self) -> Self {
        Self {
            is_by_hand: true,
            ..self
        }
    }
}

impl RareParts {
    pub(super) fn set_tint(&mut self, color: Option<Rgba>) {
        let color = color.map(Prop::Fixed);
        if let Some(Media::Image(image)) = self.media.as_deref_mut() {
            image.tint = color;
        } else if let Some(field) = &mut self.field {
            field.tint = color;
        }
    }

    pub(super) fn copied(&self) -> Result<Self, &'static str> {
        if self.handlers.is_some() {
            return Err("what hears gestures");
        }
        if self.field.is_some() || self.spans.is_some() {
            return Err("what is written in or has spans");
        }
        if self.show.is_some() || self.each.is_some() || self.is_over_app {
            return Err("what makes its own content");
        }
        Ok(Self {
            floating: self.floating,
            only_fades: self.only_fades,
            outer_border: self.outer_border,
            decoration: copied(self.decoration.as_deref(), DecorationSpec::copied)?,
            motion: copied(self.motion.as_deref(), MotionSpec::copied)?,
            access: copied(self.access.as_deref(), AccessSpec::copied)?,
            media: copied(self.media.as_deref(), Media::copied)?,
            scroll: copied(self.scroll.as_deref(), ScrollSpec::copied)?,
            ..Self::default()
        })
    }
}

fn copied<T>(
    part: Option<&T>,
    copy: impl FnOnce(&T) -> Result<T, &'static str>,
) -> Result<Option<Box<T>>, &'static str> {
    part.map(|part| copy(part).map(Box::new)).transpose()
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
    pub(super) promised: Vec<usize>,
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

    pub(super) fn reads(&self, node: usize) -> bool {
        self.bindings.iter().any(|(bound, _)| *bound == node)
    }

    pub(super) fn give_rare(&mut self, node: usize, rare: RareParts) {
        self.rare.insert(node, Box::new(rare));
    }

    pub(super) fn rare(&self, node: usize) -> Option<&RareParts> {
        let is_plain = self.states[node].is_plain;
        let rare = (!is_plain).then(|| self.rare.get(&node)).flatten();
        rare.map(|rare| &**rare)
    }

    fn rare_mut(&mut self, node: usize) -> &mut RareParts {
        self.states[node].is_plain = false;
        self.rare.entry(node).or_default()
    }

    pub(super) fn floats(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| rare.floating.is_some())
    }

    pub(super) fn is_picture(&self, node: usize) -> bool {
        let media = self.rare(node).and_then(|rare| rare.media.as_deref());
        matches!(media, Some(Media::Image(_)))
    }

    pub(super) fn set_tint(&mut self, node: usize, color: Option<Rgba>) {
        let is_plain = self.states[node].is_plain;
        if let Some(rare) = self.rare.get_mut(&node).filter(|_| !is_plain) {
            rare.set_tint(color);
        }
    }

    pub(super) fn pose(&mut self, node: usize, pose: Pose) {
        let has_motion = self.rare(node).is_some_and(|rare| rare.motion.is_some());
        if !has_motion && pose.is_at_rest() {
            return;
        }
        let motion = self.rare_mut(node).motion.get_or_insert_default();
        match pose {
            Pose::Offset(by) => motion.offset = Some(Prop::Fixed(by)),
            Pose::Opacity(opacity) => motion.opacity = Some(Prop::Fixed(opacity)),
            Pose::Scale(by) => motion.scale = Some(Prop::Fixed(by)),
            Pose::Rotation(by) => motion.rotation = Some(Prop::Fixed(by)),
            _ => {}
        }
    }

    pub(super) fn stance(&self, node: usize) -> Stance {
        let mut stance = Stance::default();
        let Some(motion) = self.rare(node).and_then(|rare| rare.motion.as_deref()) else {
            return stance;
        };
        let fixed = |by: &Option<Prop<f32>>| by.as_ref().and_then(Prop::fixed);
        let shift = |by: &Option<Prop<[f32; 2]>>| by.as_ref().and_then(Prop::fixed);
        stance.offset = shift(&motion.offset).unwrap_or_default();
        stance.turn = Some(BoxTransform {
            scale: fixed(&motion.scale).unwrap_or(1.0),
            radians: fixed(&motion.rotation).unwrap_or_default(),
            slide: shift(&motion.slide).unwrap_or_default(),
        });
        stance
    }

    pub(super) fn is_material(&self, node: usize) -> bool {
        let media = self.rare(node).and_then(|rare| rare.media.as_deref());
        media.is_some_and(Media::is_material)
    }

    pub(super) fn scroll(&self, node: usize) -> Option<&ScrollSpec> {
        self.rare(node)?.scroll.as_deref()
    }

    pub(super) fn content(&self, node: usize, is_text: bool) -> Content {
        let has_box = self.states[node].has_box;
        let Some(rare) = self.rare(node) else {
            return Content::of([has_box, false, is_text]);
        };
        let media = rare.media.as_deref();
        let shows_view = media.is_some_and(Media::has_a_layer);
        let motion = rare.motion.as_deref();
        let is_dynamic = rare.show.is_some() || rare.each.is_some();
        let is_apart = shows_view || rare.scroll.is_some() || rare.field.is_some();
        Content {
            has_layers: is_dynamic || is_apart || motion.is_some(),
            moves: is_dynamic || motion.is_some_and(MotionSpec::moves),
            ..Content::of([
                has_box || rare.decoration.is_some(),
                media.is_some(),
                is_text,
            ])
        }
    }

    pub(super) fn has_children_of_its_own(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| {
            let is_list = rare
                .scroll
                .as_ref()
                .is_some_and(|scroll| scroll.rows.is_some());
            is_list || rare.show.is_some() || rare.each.is_some() || rare.field.is_some()
        })
    }

    pub(super) fn hides_when_empty(&self, node: usize) -> bool {
        let is_region = |rare: &RareParts| rare.show.is_some() || rare.each.is_some();
        self.rare(node).is_some_and(is_region)
    }

    pub(super) fn clips(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| rare.scroll.is_some())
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

    pub(super) fn outer_line(&mut self, node: usize) -> Option<&mut QuadStyle> {
        let is_plain = self.states[node].is_plain;
        let rare = self.rare.get_mut(&node).filter(|_| !is_plain)?;
        rare.outer_border.as_mut()
    }

    pub(super) fn set_outer_line(&mut self, node: usize, line: QuadStyle) {
        let rare = self.rare_mut(node);
        rare.outer_border = Some(line);
        rare.decoration.get_or_insert_default();
    }

    pub(super) fn has_field(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| rare.field.is_some())
    }

    pub(super) fn take_bindings_of(&mut self, node: usize) -> Vec<Binding> {
        let own = self.bindings.extract_if(.., |(bound, _)| *bound == node);
        own.map(|(_, binding)| binding).collect()
    }

    pub(super) fn describe_again(
        &mut self,
        node: usize,
        state: DraftState,
        rare: Option<Box<RareParts>>,
    ) {
        self.states[node] = DraftState {
            is_by_hand: true,
            ..state
        };
        self.rare.extend(rare.map(|rare| (node, rare)));
    }

    pub(super) fn swap_bindings(
        &mut self,
        bindings: Vec<(usize, Binding)>,
    ) -> Vec<(usize, Binding)> {
        std::mem::replace(&mut self.bindings, bindings)
    }

    pub(super) fn forget_what_was_dropped(&mut self) {
        let states = &self.states;
        self.bindings.retain(|(node, _)| states[*node].is_waiting);
    }

    pub(super) fn take_mounted_bindings(&mut self) -> Vec<Binding> {
        let states = &self.states;
        let is_mounted = |(node, _): &mut (usize, Binding)| !states[*node].is_waiting;
        let mounted = self.bindings.extract_if(.., is_mounted);
        mounted.map(|(_, binding)| binding).collect()
    }
}

impl Element {
    pub(super) fn take_rules(&mut self) -> Option<Rc<dyn Arrange>> {
        self.rare_layout.as_mut()?.rules.take()
    }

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
        let is_text = element.text.is_some();
        self.nodes.tree.insert(node, element.layout, is_text);
        if let Some(rules) = element.take_rules() {
            self.nodes.tree.arrange(node, Some(rules));
        }
        if !is_text && let Some(ends) = element.children.take_ends() {
            let tree = &mut self.nodes.tree;
            tree.adopt(node, ends);
            (self.drafts.promised).retain(|promised| tree.parent(*promised).is_none());
        }
        let (state, rare) = self.read_own(node, element, field);
        self.drafts.states[node] = state;
        self.drafts.rare.extend(rare.map(|rare| (node, rare)));
    }

    // What an element says of itself, apart from its layout and its children.
    pub(super) fn read_own(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> (DraftState, Option<Box<RareParts>>) {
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
        drafts.bind(
            node,
            look.fill
                .map(|read| Binding::Color(node, ColorOf::Box, read)),
        );
        drafts.bind(
            node,
            look.border
                .map(|read| Binding::Color(node, ColorOf::Border, read)),
        );
        let rare = element.rare_layout.take();
        for update in rare.into_iter().flat_map(|rare| rare.updates) {
            drafts.bind(node, Some(Binding::Layout(node, update)));
        }
        let text = element.text.take();
        let spans = text.and_then(|text| self.shape_label(node, text));
        let is_plain = is_plain && spans.is_none();
        let rare = (!is_plain).then(|| {
            Box::new(RareParts {
                is_over_app: element.is_over_app,
                floating,
                only_fades,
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
            })
        });
        let state = DraftState {
            is_waiting: true,
            has_box: look.has_box,
            is_plain,
            is_by_hand: false,
        };
        (state, rare)
    }

    pub(super) fn restyle_draft(&mut self, node: usize, change: impl FnOnce(&mut Style)) {
        let mut style = self.nodes.tree.style(node);
        change(&mut style);
        self.nodes.tree.restyle(node, style);
    }

    // What was described and is not to be shown goes, but for the nodes in it that others hold.
    pub(super) fn free_linked_drafts(&mut self, first: usize) {
        let tree = &self.nodes.tree;
        let linked = std::iter::successors(Some(first), |node| tree.next_sibling(*node));
        let mut linked: Vec<usize> = linked.collect();
        let held = linked.iter().flat_map(|root| self.held_in(*root));
        let held: Vec<usize> = held.collect();
        for node in &held {
            self.nodes.tree.detach(*node);
        }
        if !held.is_empty() {
            (self.drafts.promised).retain(|promised| !held.contains(promised));
            linked.retain(|root| !held.contains(root));
        }
        self.free_drafts(linked);
    }

    pub(super) fn free_drafts(&mut self, mut pending: Vec<usize>) {
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            self.drop_draft(node);
            self.nodes.noted[node] = false;
            self.forget_edits(node);
            self.free(node);
        }
        self.drafts.forget_what_was_dropped();
    }

    pub(super) fn drop_draft(&mut self, node: usize) {
        drop(self.drafts.take(node));
        self.free_label(node);
    }

    pub(super) fn take_drafts_from(&mut self, old: &mut Self) {
        self.nodes = std::mem::take(&mut old.nodes);
        self.drafts = std::mem::take(&mut old.drafts);
        self.masks = std::mem::take(&mut old.masks);
        self.edits.scopes = std::mem::take(&mut old.edits.scopes);
        (self.edits.scopes).retain(|node, _| self.drafts.is_waiting(*node));
        self.edits.has_nodes = old.edits.has_nodes;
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
        self.nodes.free = FreeSlots::new();
        for node in (0..count).rev() {
            if !self.drafts.states[node].is_waiting {
                self.nodes.tree.detach(node);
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
