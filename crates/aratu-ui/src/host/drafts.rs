//! Elements that were given to a parent. They are in the columns of the host already, and wait there
//! to be mounted with it, so that a screen is never in memory as a tree of descriptions.

pub(super) mod state;

use std::cell::RefCell;
use std::rc::Rc;

use aratu_layout::{Arrange, Joins, Length, Side, Style};
use aratu_scene::{FreeSlots, QuadStyle, Rgba};

use super::bindings::{Binding, ColorOf, Pose};
use super::boxes::BoxLook;
use super::by_node::ByNode;
use super::edits::following::Painted;
use super::edits::poses::Stance;
use super::moving::Moving;
use super::nodes::NodeRef;
use super::panes::BoxTransform;
use super::{HOST, Host, with};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::element::Element;
use crate::element::access::AccessSpec;
use crate::element::content::Content;
use crate::element::decoration::DecorationSpec;
use crate::element::fields::FieldSpec;
use crate::element::handlers::Handlers;
use crate::element::lists::{EachSpec, ScrollSpec, ShowSpec};
use crate::element::media::Media;
use crate::element::motion::{MotionSpec, ScaleProp};
use crate::element::props::Prop;
use crate::rich::Parts;
use crate::work;
use state::{DraftState, Marks};

// Room for the parts of so many elements stays for the next ones.
const SPARE_AFTER_MOUNT: usize = 16;

thread_local! {
    static ABANDONED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&ABANDONED, Vec::new());
}

#[derive(Default)]
pub(crate) struct Children {
    ends: Option<[u32; 2]>,
}

#[derive(Default)]
pub(crate) struct PushedNode {
    pub(crate) may_cover: bool,
    pub(crate) may_join: bool,
}

impl Children {
    pub(crate) fn is_empty(&self) -> bool {
        self.ends.is_none()
    }

    pub(crate) fn end_in_no_row(&self) -> bool {
        self.ends.is_none_or(|[_, last]| {
            with(|host| host.nodes.tree.joins(last as usize)) == Joins::Neighbors
        })
    }

    pub(crate) fn last(&self) -> Option<u32> {
        self.ends.map(|[_, last]| last)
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

    pub(crate) fn push_node(&mut self, node: NodeRef) -> PushedNode {
        let ends = self.ends;
        let mut pushed = PushedNode::default();
        let with_node = with(|host| {
            let node = host.promise(node)?;
            let tree = &host.nodes.tree;
            (pushed.may_cover, pushed.may_join) = (tree.may_cover(node), tree.may_join(node));
            let Some([first, last]) = ends else {
                return Some([node as u32; 2]);
            };
            host.nodes.tree.link(last as usize, node);
            Some([first, node as u32])
        });
        self.ends = with_node.or(ends);
        pushed
    }
}

pub(crate) fn raise_side_padding(rows: &[u32], least: [f32; 2]) {
    with(|host| host.raise_side_padding(rows, least));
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
    pub(super) parts: Option<Box<Parts>>,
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

    pub(super) fn set_ground(&mut self, color: Rgba) {
        if let Some(Media::Material(spec)) = self.media.as_deref_mut() {
            spec.ground = Some(Prop::Fixed(color));
        }
    }

    pub(super) fn copied(&self) -> Result<Self, &'static str> {
        if self.field.is_some() || self.parts.is_some() {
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
            handlers: copied(self.handlers.as_deref(), Handlers::copied)?,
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
    rare: ByNode<RareParts>,
    bindings: Vec<(usize, Binding)>,
    pub(super) promised: Vec<usize>,
}

impl Drafts {
    pub(super) fn is_empty(&self) -> bool {
        !(0..self.states.len()).any(|node| self.is_waiting(node))
    }

    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        self.states.capacity() * size_of::<DraftState>() + self.rare.bytes()
    }

    pub(super) fn truncate(&mut self, nodes: usize) {
        self.states.truncate(nodes);
        self.states.shrink_to_fit();
        self.rare.truncate(nodes);
    }

    pub(super) fn is_waiting(&self, node: usize) -> bool {
        self.states[node].has_any(Marks::IS_WAITING)
    }

    pub(super) fn is_by_hand(&self, node: usize) -> bool {
        self.states[node].has_any(Marks::IS_BY_HAND)
    }

    pub(super) fn follows(&self, node: usize) -> bool {
        self.states[node].has_any(Marks::FOLLOWS)
    }

    pub(super) fn expect_to_follow(&mut self, node: usize) {
        self.states[node].add(Marks::FOLLOWS);
    }

    pub(super) fn hold_by_hand(&mut self, node: usize) {
        self.states[node].add(Marks::IS_BY_HAND);
    }

    pub(super) fn is_raised(&self, node: usize) -> bool {
        self.states[node].has_any(Marks::IS_RAISED)
    }

    pub(super) fn raise(&mut self, node: usize, is_raised: bool) {
        self.states[node].set(Marks::IS_RAISED, is_raised);
    }

    pub(super) fn has_covers(&self, parent: usize) -> bool {
        self.states[parent].has_any(Marks::HAS_COVERS)
    }

    pub(super) fn may_float_by_hand(&self, node: usize) -> bool {
        const EITHER: Marks = Marks::IS_BY_HAND
            .and(Marks::IS_RAISED)
            .and(Marks::HAS_COVERS);
        self.states[node].has_any(EITHER)
    }

    pub(super) fn set_has_covers(&mut self, parent: usize, has_covers: bool) {
        self.states[parent].set(Marks::HAS_COVERS, has_covers);
    }

    pub(super) fn give_box(&mut self, node: usize, is_seen: bool) {
        self.states[node].add(Marks::HAS_BOX.only_if(is_seen));
    }

    pub(super) fn reads(&self, node: usize) -> bool {
        self.bindings.iter().any(|(bound, _)| *bound == node)
    }

    pub(super) fn rare(&self, node: usize) -> Option<&RareParts> {
        self.rare.get(node)
    }

    fn rare_mut(&mut self, node: usize) -> &mut RareParts {
        self.rare.get_or_insert_with(node, RareParts::default)
    }

    pub(super) fn set_floating(&mut self, node: usize, floating: Option<Content>) {
        if floating.is_some() || self.rare.holds(node) {
            self.rare_mut(node).floating = floating;
        }
    }

    pub(super) fn floats(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| rare.floating.is_some())
    }

    pub(super) fn is_picture(&self, node: usize) -> bool {
        let media = self.rare(node).and_then(|rare| rare.media.as_deref());
        matches!(media, Some(Media::Image(_)))
    }

    pub(super) fn set_tint(&mut self, node: usize, color: Option<Rgba>) {
        if let Some(rare) = self.rare.get_mut(node) {
            rare.set_tint(color);
        }
    }

    pub(super) fn set_ground(&mut self, node: usize, color: Rgba) {
        if let Some(rare) = self.rare.get_mut(node) {
            rare.set_ground(color);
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
            Pose::Scale(by) => motion.scale = Some(ScaleProp::Axes(Prop::Fixed(by))),
            Pose::Rotation(by) => motion.rotation = Some(Prop::Fixed(by)),
            _ => {}
        }
    }

    // Has the element in a pane of its own from the start, for what will move it.
    pub(super) fn expect_to_move(&mut self, node: usize, moving: &Moving) {
        let motion = self.rare_mut(node).motion.get_or_insert_default();
        if moving.turns() {
            (motion.scale).get_or_insert(ScaleProp::Both(Prop::Fixed(1.0)));
        }
        motion.offset.get_or_insert(Prop::Fixed([0.0, 0.0]));
    }

    pub(super) fn take_painting(&mut self, node: usize, part: Painted) -> Vec<(usize, Binding)> {
        if !self.is_waiting(node) {
            return Vec::new();
        }
        let paints_it =
            |(_, binding): &mut (usize, Binding)| binding.paints() == Some((node, part));
        self.bindings.extract_if(.., paints_it).collect()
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
            scale: (motion.scale.as_ref().and_then(ScaleProp::fixed)).unwrap_or([1.0, 1.0]),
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
        let has_box = self.states[node].has_any(Marks::HAS_BOX);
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

    pub(super) fn hide_if_shown_at_times(&mut self, node: usize, is_hidden: bool) -> bool {
        let rare = self.rare.get_mut(node);
        let show = rare.and_then(|rare| rare.show.as_mut());
        show.map(|show| show.is_hidden = is_hidden).is_some()
    }

    pub(super) fn with_parts(&self) -> impl Iterator<Item = usize> + '_ {
        let rare = self.rare.iter();
        let with_parts = rare.filter(|(_, rare)| rare.parts.is_some());
        with_parts.map(|(node, _)| node)
    }

    pub(super) fn take_parts(&mut self, node: usize) -> Option<Box<Parts>> {
        self.rare.get_mut(node)?.parts.take()
    }

    pub(super) fn clips(&self, node: usize) -> bool {
        self.rare(node).is_some_and(|rare| rare.scroll.is_some())
    }

    pub(super) fn bind(&mut self, node: usize, binding: Option<Binding>) {
        if let Some(binding) = binding {
            self.bindings.push((node, binding));
            self.expect_to_follow(node);
        }
    }

    pub(super) fn wait(&mut self, node: usize, has_box: bool, has_covers: bool) {
        let covers = Marks::HAS_COVERS.only_if(has_covers);
        let marks = Marks::HAS_BOX.only_if(has_box).and(covers);
        self.states[node].add(Marks::IS_WAITING.and(marks));
    }

    // Returns whether it has a box. Those with rare parts have them taken after this.
    pub(super) fn take(&mut self, node: usize) -> bool {
        let has_box = self.states[node].has_any(Marks::HAS_BOX);
        self.states[node].clear(Marks::IS_WAITING.and(Marks::HAS_BOX));
        has_box
    }

    pub(super) fn take_rare(&mut self, node: usize) -> Option<RareParts> {
        self.rare.remove(node)
    }

    pub(super) fn drop_rare(&mut self, node: usize) {
        if self.rare.holds(node) {
            self.rare.remove(node);
        }
    }

    pub(super) fn outer_line(&mut self, node: usize) -> Option<&mut QuadStyle> {
        self.rare.get_mut(node)?.outer_border.as_mut()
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

    pub(super) fn swap_bindings(
        &mut self,
        bindings: Vec<(usize, Binding)>,
    ) -> Vec<(usize, Binding)> {
        std::mem::replace(&mut self.bindings, bindings)
    }

    pub(super) fn forget_what_was_dropped(&mut self) {
        let states = &self.states;
        self.bindings
            .retain(|(node, _)| states[*node].has_any(Marks::IS_WAITING));
    }

    pub(super) fn take_mounted_bindings(&mut self) -> Vec<Binding> {
        let states = &self.states;
        let is_mounted =
            |(node, _): &mut (usize, Binding)| !states[*node].has_any(Marks::IS_WAITING);
        let mounted = self.bindings.extract_if(.., is_mounted);
        let mounted = mounted.map(|(_, binding)| binding).collect();
        self.bindings.shrink_to(SPARE_AFTER_MOUNT);
        self.rare.shrink_to(SPARE_AFTER_MOUNT);
        mounted
    }
}

impl Element {
    pub(super) fn take_rules(&mut self) -> Option<Rc<dyn Arrange>> {
        self.rare_layout.as_mut()?.rules.take()
    }

    pub(crate) fn into_draft(mut self) -> usize {
        let field = self.extract_field();
        let draft = with(|host| host.add_draft(&mut self, field));
        self.keep_spare();
        draft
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
        element.fit_what_it_shows();
        let is_text = element.text.is_some();
        self.nodes.tree.insert(node, element.layout, is_text);
        if element.rare_layout.is_some() {
            self.write_rare_layout(node, element);
        }
        if !is_text && let Some(ends) = element.children.take_ends() {
            let tree = &mut self.nodes.tree;
            tree.adopt(node, ends);
            (self.drafts.promised).retain(|promised| tree.parent(*promised).is_none());
        }
        if element.edges.may_join() {
            self.lie_as_said(node, element);
        }
        let has_box = self.read_own(node, element, field);
        self.drafts.wait(node, has_box, element.has_floating_child);
    }

    #[inline(never)]
    fn write_rare_layout(&mut self, node: usize, element: &mut Element) {
        if let Some(rules) = element.take_rules() {
            self.nodes.tree.arrange(node, Some(rules));
        }
        self.settle_padding(node, element);
    }

    pub(super) fn settle_padding(&mut self, node: usize, element: &mut Element) {
        if element.keeps_padding() {
            self.nodes.tree.keep_padding(node);
        } else if let Some((rows, sides)) = element.take_rows_to_raise() {
            self.raise_side_padding(&rows, sides);
        }
    }

    fn raise_side_padding(&mut self, rows: &[u32], least: [f32; 2]) {
        for row in rows.iter().map(|row| *row as usize) {
            let mut style = self.nodes.tree.style(row);
            let mut grows = false;
            for (side, least) in [Side::PaddingLeft, Side::PaddingRight]
                .into_iter()
                .zip(least)
            {
                if matches!(style.length(side), Length::Points(own) if own < least) {
                    style.set(side, Length::Points(least));
                    grows = true;
                }
            }
            if grows {
                self.nodes.tree.restyle(row, style);
            }
        }
    }

    #[inline(never)]
    pub(super) fn lie_as_said(&mut self, node: usize, element: &Element) {
        let tree = &mut self.nodes.tree;
        if element.joins_as_children() {
            tree.join_as_children(node);
        } else {
            tree.join(node, element.edges.joins());
        }
    }

    // What an element says of itself, apart from its layout and its children. What few of them say
    // is put among the rare parts. Returns whether it has a box.
    pub(super) fn read_own(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> bool {
        if field.is_none() && element.is_plain() {
            self.read::<true>(node, element, None)
        } else {
            self.read::<false>(node, element, field)
        }
    }

    // Most elements are plain, so what they have none of is not asked of them.
    fn read<const IS_PLAIN: bool>(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> bool {
        let is_field = !IS_PLAIN && field.is_some();
        let floats = !IS_PLAIN && element.floats && !element.is_over_app;
        let floating = floats.then(|| element.content());
        let only_fades = !IS_PLAIN && !floats && element.only_fades();
        let has_properties = || element.decoration.is_some() || element.has_rare_properties();
        self.nodes.sources[node] = element.source;
        work::note_element(element.source);
        self.nodes.noted[node] = !IS_PLAIN && (is_field || has_properties());
        let is_handled = !IS_PLAIN && (is_field || element.is_handled());
        let is_hit = is_handled || element.has_parts();
        let look = BoxLook::take_from::<IS_PLAIN>(element, is_hit);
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
        if let Some(rare) = element.rare_layout.take() {
            for update in rare.updates.into_iter().chain(rare.padding) {
                drafts.bind(node, Some(Binding::Layout(node, update)));
            }
            let is_shown_at_times = element.show.is_some();
            let hidden = rare
                .hidden
                .filter(|_| is_shown_at_times || !element.layout.hidden);
            drafts.bind(node, hidden.map(|read| Binding::Hidden(node, read)));
        }
        let text = element.text.take();
        let parts = text.and_then(|text| self.shape_label(node, text));
        if !IS_PLAIN || parts.is_some() {
            let rare = RareParts {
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
                parts,
            };
            self.give_rare(node, rare);
        }
        look.has_box
    }

    pub(super) fn give_rare(&mut self, node: usize, rare: RareParts) {
        let handlers = rare.handlers.as_ref();
        if let Some(is_mirrored) = handlers.and_then(|handlers| handlers.is_mirrored) {
            self.mirror.set(node, is_mirrored);
        }
        self.drafts.rare.insert(node, rare);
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
        self.drafts.take(node);
        self.drafts.drop_rare(node);
        self.free_label(node);
        if self.nodes.noted[node] {
            self.handlers.links.remove(&node);
        }
    }

    pub(super) fn take_drafts_from(&mut self, old: &mut Self) {
        self.nodes = std::mem::take(&mut old.nodes);
        self.drafts = std::mem::take(&mut old.drafts);
        self.masks = std::mem::take(&mut old.masks);
        self.mirror = std::mem::take(&mut old.mirror);
        self.edits.scopes = std::mem::take(&mut old.edits.scopes);
        (self.edits.scopes).retain(|node, _| self.drafts.is_waiting(*node));
        self.edits.has_nodes = old.edits.has_nodes;
        self.boxes.styles = std::mem::take(&mut old.boxes.styles);
        self.labels.all = std::mem::take(&mut old.labels.all);
        self.labels.spots = std::mem::take(&mut old.labels.spots);
        self.labels.free = std::mem::take(&mut old.labels.free);
        self.labels.of_node = std::mem::take(&mut old.labels.of_node);
        let len = self.nodes.frames.len();
        self.boxes.quads.resize(len, None);
        self.pictures.of_node.grow(len);
        self.panes.of_node.grow(len);
        self.panes.moved.grow(len);
        self.nodes.free = FreeSlots::new();
        for node in (0..self.nodes.count).rev() {
            if !self.drafts.is_waiting(node) {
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
