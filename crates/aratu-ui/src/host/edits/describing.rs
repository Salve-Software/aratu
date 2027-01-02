//! An element that is described again. It keeps its place, its children, its focus and how far it
//! scrolled, and all the rest becomes what the new description says: what takes no layer at once,
//! and what does with the next flush.

use aratu_reactive::Scope;
use aratu_scene::{QuadStyle, Rgba, Scene};

use crate::element::Element;
use crate::element::access::AccessSpec;
use crate::element::content::Paints;
use crate::element::fields::FieldSpec;
use crate::element::lists::ScrollSpec;
use crate::element::media::Media;
use crate::element::motion::MotionSpec;
use crate::element::props::Prop;
use crate::host::Host;
use crate::host::bindings::{Binding, Motion, Pose, scaling};
use crate::host::drafts::RareParts;
use crate::host::dynamic::DeferredWork;
use crate::host::nodes::NodeRef;
use crate::host::pane_order::before::Onto;
use crate::host::panes::BoxTransform;

pub(super) struct Renewal {
    has_box: bool,
    rare: RareParts,
    bindings: Vec<Binding>,
    moving: Vec<Motion>,
    words: Option<Words>,
}

// The texts inside of a field, of which one was described and the other is on the screen.
#[derive(Clone, Copy)]
pub(crate) struct Words {
    pub(crate) new: usize,
    pub(crate) old: usize,
}

impl Renewal {
    pub(super) fn give_box(&mut self, is_seen: bool) {
        self.has_box |= is_seen;
    }

    pub(super) fn words(&self) -> Option<Words> {
        self.words
    }

    pub(super) fn is_material(&self) -> bool {
        self.rare.media.as_deref().is_some_and(Media::is_material)
    }

    pub(super) fn scroll(&self) -> Option<&ScrollSpec> {
        self.rare.scroll.as_deref()
    }

    pub(super) fn take_sizes(&mut self) -> impl Iterator<Item = Binding> {
        (self.bindings).extract_if(.., |binding| binding.decides_size())
    }

    pub(super) fn outer_line(&mut self) -> Option<&mut QuadStyle> {
        self.rare.outer_border.as_mut()
    }

    pub(super) fn set_tint(&mut self, color: Option<Rgba>) {
        self.rare.set_tint(color);
    }

    pub(super) fn set_ground(&mut self, color: Rgba) {
        self.rare.set_ground(color);
    }
}

impl Host {
    pub(super) fn describe(
        &mut self,
        target: NodeRef,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> Option<Scope> {
        let node = self.live(target)?;
        self.expect_the_same_kind(node, element, field.is_some());
        element.fit_what_it_shows();
        self.edits.has_new_sizes = true;
        let words = element.children.take_ends().map(|[first, _]| first);
        if self.drafts.is_waiting(node) {
            self.forget_what_it_follows(node);
            self.describe_draft(node, element, field, words);
            return self.edits.own_scopes.remove(&node);
        }
        self.forget_what_it_follows(node);
        self.edits.lined.retain(|(lined, _)| *lined != target);
        if element.show.is_some() {
            self.hide(node, false);
        }
        let words = words.map(|new| self.swap_words(node, new));
        let rules = element.take_rules();
        self.set_node_layout(target, element.layout, rules);
        self.settle_padding(node, element);
        self.lie_as_said(node, element);
        let (label, is_noted) = (self.labels.of_node.take(node), self.nodes.noted[node]);
        let has_box = self.read_own_again(node, element, field);
        self.corners_or_border_changed(node);
        self.nodes.noted[node] |= is_noted;
        if let Some(label) = label {
            self.rewrite_label(node, label);
        }
        let mut rare = self.drafts.take_rare(node).unwrap_or_default();
        let mut bindings = self.drafts.take_bindings_of(node);
        self.remove_handlers(node);
        if let Some(handlers) = rare.handlers.take() {
            self.add_handlers(node, *handlers, &mut bindings);
        }
        self.renew_access(node, rare.access.take());
        if let Some(parts) = rare.parts.take() {
            self.show_parts(node, *parts, &mut bindings);
        }
        let motion = rare
            .motion
            .take()
            .map_or_else(MotionSpec::default, |motion| *motion);
        let moving = self.renew_motion(node, motion, &mut bindings);
        let renewal = Renewal {
            has_box,
            rare,
            bindings,
            moving,
            words,
        };
        if self.edits.renewals.insert(node, renewal).is_none() {
            self.edits.renewed.push(target);
        }
        self.edits.own_scopes.remove(&node)
    }

    fn swap_words(&mut self, node: usize, new: usize) -> Words {
        let shown = self.nodes.tree.first_child(node).unwrap_or(new);
        self.nodes.tree.detach(shown);
        let before = self.edits.renewals.get(&node).and_then(Renewal::words);
        if before.is_some() {
            self.free_linked_drafts(shown);
        }
        self.nodes.tree.append(node, new);
        self.show_text_of_field(node, new);
        self.touch(node);
        let old = before.map_or(shown, |before| before.old);
        Words { new, old }
    }

    fn expect_the_same_kind(&self, node: usize, element: &Element, is_field: bool) {
        assert!(
            self.drafts.is_by_hand(node),
            "an element described in another is described again with it: hold it with `Node::new`"
        );
        let is_waiting = self.drafts.is_waiting(node);
        let was_text = self.labels.of_node.get(node).is_some();
        assert!(
            (was_text, self.is_field(node)) == (element.text.is_some(), is_field),
            "a text stays a text, and a field a field"
        );
        assert!(
            is_field || element.children.is_empty(),
            "an element described again keeps its children and its mask: put others in it"
        );
        assert!(
            element.is_over_app == self.is_over_app(node),
            "an overlay stays an overlay"
        );
        let scroll = element.scroll.as_ref();
        let list = scroll.filter(|scroll| scroll.rows.is_some());
        let shows_its_own = list.is_some() || element.show.is_some() || element.each.is_some();
        assert!(
            is_field || is_waiting || self.has_children_of_its_own(node) == shows_its_own,
            "a list stays a list, and so do `show` and `each`"
        );
        let shown = self.panes.of_node.get(node);
        let has_the_ways_of = |list: &ScrollSpec| {
            shown.is_none_or(|pane| {
                let pane = &self.panes[pane];
                (list.axis, list.goes_both_ways) == (pane.way.axis, pane.across.is_some())
            })
        };
        assert!(
            list.is_none_or(|list| has_the_ways_of(list)),
            "a list goes on scrolling the way it did"
        );
        assert!(
            !self.hides_when_empty(node) || self.is_to_clip(node) == element.scroll.is_some(),
            "what shows its own content clips it from the start, or never does"
        );
    }

    pub(super) fn is_field(&self, node: usize) -> bool {
        let is_to_be = self.drafts.is_waiting(node) && self.drafts.has_field(node);
        is_to_be || self.fields.by_node.contains_key(&node)
    }

    fn is_to_clip(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            self.drafts.clips(node)
        } else {
            self.clips(node)
        }
    }

    fn describe_draft(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
        words: Option<usize>,
    ) {
        let was_picture = self.drafts.is_picture(node);
        self.drafts.take(node);
        self.drafts.drop_rare(node);
        drop(self.drafts.take_bindings_of(node));
        self.free_label(node);
        if self.nodes.noted[node] {
            self.handlers.links.remove(&node);
        }
        let rules = element.take_rules();
        self.set_node_layout(self.node_ref(node), element.layout, rules);
        self.settle_padding(node, element);
        self.lie_as_said(node, element);
        if let Some(words) = words {
            if let Some(before) = self.nodes.tree.first_child(node) {
                self.nodes.tree.detach(before);
                self.free_linked_drafts(before);
            }
            self.nodes.tree.append(node, words);
        }
        let has_box = self.read_own_again(node, element, field);
        self.drafts.wait(node, has_box, false);
        if was_picture != self.drafts.is_picture(node) {
            self.float_children_or_not(node);
        }
    }

    fn read_own_again(
        &mut self,
        node: usize,
        element: &mut Element,
        field: Option<Box<FieldSpec>>,
    ) -> bool {
        let before = self.mirror.take(node);
        let has_box = self.read_own(node, element, field);
        if self.mirror.was_any && self.mirror.own(node) != before {
            self.turn_around();
        }
        has_box
    }

    fn float_children_or_not(&mut self, node: usize) {
        let children = self.nodes.tree.children(node);
        let children: Vec<_> = children.map(|child| self.node_ref(child)).collect();
        self.edits.floated.extend(children);
    }

    fn renew_access(&mut self, node: usize, access: Option<Box<AccessSpec>>) {
        match access {
            Some(access) => self.accessibility.describe(node, *access),
            None => self.accessibility.forget(node),
        }
    }

    fn renew_motion(
        &mut self,
        node: usize,
        mut spec: MotionSpec,
        bindings: &mut Vec<Binding>,
    ) -> Vec<Motion> {
        if let Some(own) = self.panes.moved.get(node) {
            self.motions.forget(own);
        }
        self.animate_layout_of(node, &mut spec);
        let opacity = spec.take_opacity();
        let mut moving = Vec::new();
        let nowhere = [0.0, 0.0];
        let mut renew = |pose: Result<Pose, Motion>| match pose {
            Ok(pose) => self.pose_by_hand(node, pose),
            Err(motion) => moving.push(motion),
        };
        renew(match spec.offset.unwrap_or(Prop::Fixed(nowhere)) {
            Prop::Fixed(by) => Ok(Pose::Offset(by)),
            Prop::Reactive(by) => Err(Motion::Offset(by)),
        });
        renew(match opacity.unwrap_or(Prop::Fixed(1.0)) {
            Prop::Fixed(opacity) => Ok(Pose::Opacity(opacity)),
            Prop::Reactive(opacity) => Err(Motion::Opacity(opacity)),
        });
        renew(match spec.scale {
            Some(by) => scaling(by).map(Pose::Scale),
            None => Ok(Pose::Scale([1.0, 1.0])),
        });
        renew(match spec.rotation.unwrap_or(Prop::Fixed(0.0)) {
            Prop::Fixed(radians) => Ok(Pose::Rotation(radians)),
            Prop::Reactive(radians) => Err(Motion::Rotation(radians)),
        });
        renew(match spec.slide.unwrap_or(Prop::Fixed(nowhere)) {
            Prop::Fixed(by) => Ok(Pose::Slide(by)),
            Prop::Reactive(by) => Err(Motion::Slide(by)),
        });
        renew(match spec.layout_shift {
            None => Ok(Pose::Layout([0.0; 4])),
            Some(shift) => Err(Motion::Layout(shift)),
        });
        match spec.shared {
            Some(shared) => moving.push(self.share_element(node, shared, bindings)),
            None => self.stop_sharing(node),
        }
        moving
    }

    pub(super) fn renew(
        &mut self,
        scene: &mut Scene,
        target: NodeRef,
        work: &mut Vec<DeferredWork>,
    ) {
        let renewal = self.edits.renewals.remove(&target.node);
        let Some((node, renewal)) = self.live(target).zip(renewal) else {
            return;
        };
        let Renewal {
            has_box,
            mut rare,
            mut bindings,
            moving,
            words,
        } = renewal;
        self.renew_media(scene, node, rare.media.take(), &mut bindings);
        self.renew_scroll(scene, node, rare.scroll.take(), &mut bindings);
        self.renew_content(node, &mut rare, &mut bindings);
        self.renew_box(scene, (node, has_box), &mut rare, &mut bindings);
        if let Some((spec, words)) = rare.field.take().zip(words) {
            self.renew_field(scene, node, *spec, words, &mut bindings);
        }
        if !moving.is_empty() {
            self.make_room_in_float(scene, node);
            let own = self.give_pane(scene, node);
            self.moves_in_float(node);
            let turn = &mut self.panes[own].transform_values;
            turn.get_or_insert(BoxTransform::AT_REST);
            bindings.push(Binding::Motions(own, moving));
        }
        self.separate_picture(scene, node);
        if !bindings.is_empty() {
            work.push(DeferredWork::Bind(self.own_scope(node), bindings));
        }
    }

    fn renew_media(
        &mut self,
        scene: &mut Scene,
        node: usize,
        media: Option<Box<Media>>,
        bindings: &mut Vec<Binding>,
    ) {
        let had_picture = self.pictures.of_node.get(node).is_some();
        let had_view = self.native_views.number(node).is_some();
        let had_material = self.native_views.is_material(node);
        let media = media.map(|media| *media);
        let has_picture = matches!(&media, Some(Media::Image(_)));
        let has_view = matches!(&media, Some(Media::NativeView(_)));
        let has_material = media.as_ref().is_some_and(Media::is_material);
        if had_picture && !has_picture {
            self.remove_picture(scene, node);
        }
        if (had_view && !has_view) || (had_material && !has_material) {
            self.remove_native_view(scene, node);
        }
        match media {
            Some(Media::Image(spec)) if had_picture => self.change_picture(node, spec, bindings),
            Some(Media::Image(spec)) => {
                self.paint_in_float(node, Paints::Mixed);
                let layer = self.layer_of_new_picture(scene, node);
                let pane = self.painted_in(node);
                self.add_picture((layer, pane, node), spec, bindings);
            }
            Some(Media::NativeView(view)) if !had_view => {
                self.make_room_in_float(scene, node);
                let pane = self.painted_in(node);
                self.add_native_view(scene, pane, node, view);
            }
            Some(Media::Material(material)) if had_material => {
                self.change_material(node, material, bindings);
            }
            Some(Media::Material(material)) => {
                self.make_room_in_float(scene, node);
                let pane = self.painted_in(node);
                self.add_material(scene, pane, node, material, bindings);
                self.carry_content(scene, node, &mut Onto::top_of(pane));
            }
            _ => {}
        }
        if had_picture != has_picture {
            self.float_children_or_not(node);
        }
        self.touch(node);
        self.pending.layout = true;
    }

    fn renew_scroll(
        &mut self,
        scene: &mut Scene,
        node: usize,
        spec: Option<Box<ScrollSpec>>,
        bindings: &mut Vec<Binding>,
    ) {
        let own = self.panes.of_node.get(node);
        if own.is_some_and(|pane| self.panes[pane].node.is_none()) {
            return;
        }
        let children: Vec<usize> = self.nodes.tree.children(node).collect();
        let pane = match (own, spec.is_some()) {
            (None, false) => return,
            (Some(pane), true) => pane,
            (None, true) => {
                self.make_room_in_float(scene, node);
                let pane = self.open_pane(scene, Some(node), self.painted_in(node));
                self.panes.of_node.set(node, pane);
                self.own_by_hand(node, pane);
                self.first_layer(scene, pane);
                self.look.wait_for_scroll_view();
                for child in children {
                    self.carry(scene, child, pane);
                }
                pane
            }
            (Some(pane), false) => {
                self.panes.of_node.take(node);
                let around = self.painted_in(node);
                for child in children {
                    self.carry(scene, child, around);
                }
                self.touch_inside(node);
                return self.close_pane(scene, pane);
            }
        };
        let Some(mut spec) = spec else {
            return;
        };
        if self.panes[pane].only_clips && !spec.only_clips {
            self.lowest_layer(scene, pane);
            self.look.wait_for_scroll_view();
        }
        let has_turned = self.panes[pane].way.axis != spec.axis;
        if has_turned || self.panes[pane].across.is_some() != spec.goes_both_ways {
            self.renew_indicators(scene, pane, [None; 2]);
        }
        if has_turned {
            let pane = &mut self.panes[pane];
            pane.way.scrolled = pane.way.travel.least;
            (pane.way.elastic, pane.pull, pane.across) = (None, None, None);
        }
        let lag = self.panes[pane].lag.take();
        if let Some(lag) = lag.filter(|_| !has_turned) {
            self.go_on_lagging(pane, &lag);
        }
        self.set_scroll(pane, &mut spec, bindings);
        self.renew_indicators(scene, pane, [spec.indicator, spec.indicator_across]);
        if let Some(rows) = spec.rows.take() {
            self.renew_rows(pane, rows, bindings);
        }
        self.panes[pane].forget_end_of_content();
        self.touch_inside(node);
        self.pending.layout = true;
    }

    fn renew_content(&mut self, node: usize, rare: &mut RareParts, bindings: &mut Vec<Binding>) {
        let Some(pane) = self.panes.of_node.get(node) else {
            return;
        };
        if let Some(spec) = rare.show.take() {
            self.renew_region(pane, spec.build);
            bindings.push(Binding::Shown(pane, spec.when));
        }
        if let Some(spec) = rare.each.take() {
            bindings.push(Binding::Each(pane, spec.list));
        }
    }

    fn renew_box(
        &mut self,
        scene: &mut Scene,
        (node, has_box): (usize, bool),
        rare: &mut RareParts,
        bindings: &mut Vec<Binding>,
    ) {
        let (trim, border) = (rare.decoration.take(), rare.outer_border.take());
        let is_plain = trim.is_none() && !self.boxes.decorations.holds(node);
        if is_plain && has_box == self.boxes.quads[node].is_some() {
            return self.boxes.changed_styles.extend(has_box.then_some(node));
        }
        let before = self.layer_of_quads(node);
        self.remove_decoration(scene, node);
        self.remove_box(scene, node);
        if !has_box && trim.is_none() {
            return before
                .into_iter()
                .for_each(|layer| self.leave_layer(scene, layer));
        }
        self.paint_in_float(node, Paints::Boxes);
        let layer = before.unwrap_or_else(|| self.layer_under_content(scene, node));
        match trim {
            Some(spec) => {
                self.add_decorated_box_in(scene, (layer, node), has_box, *spec, border, bindings);
            }
            None => self.add_box_in(scene, layer, node),
        }
        self.raise_inside(scene, node, layer);
        self.fields_changed();
        self.touch(node);
        self.pending.layout = true;
    }
}
