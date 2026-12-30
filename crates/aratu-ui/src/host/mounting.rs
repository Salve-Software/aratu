//! Mounts and unmounts elements.

use aratu_reactive::owner;
use aratu_scene::Scene;

use super::bindings::{Binding, Motion, bind, scaling};
use super::by_node::take_of;
use super::dynamic::{KeyedChildren, ShowRegion};
use super::nodes::ROOT;
use super::panes::{BoxTransform, Seal};
use super::pull::Pull;
use super::way::Way;
use super::{Host, with};
use crate::Insets;
use crate::element::Element;
use crate::element::handlers::Handlers;
use crate::element::lists::{EachSpec, ScrollSpec, ShowSpec};
use crate::element::media::Media;
use crate::element::motion::{MotionSpec, are_any_mapped};
use crate::element::props::Prop;
use crate::transition::Presence;

type DynamicParts = (
    Option<Box<ScrollSpec>>,
    Option<Box<ShowSpec>>,
    Option<EachSpec>,
);

impl Host {
    pub(super) fn mount_draft(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        parent: Option<usize>,
    ) -> Vec<Binding> {
        let mut inside = Vec::new();
        self.attach(scene, pane, node, parent, &mut inside);
        let mut bindings = self.drafts.take_mounted_bindings();
        bindings.append(&mut inside);
        bindings
    }

    pub(super) fn attach(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) {
        if let Some(parent) = parent {
            self.nodes.tree.append(parent, node);
        }
        self.show_draft(scene, pane, node, bindings);
    }

    fn show_draft(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        bindings: &mut Vec<Binding>,
    ) {
        if self.drafts.may_float_by_hand(node) {
            self.float_by_hand(node);
        }
        let has_box = self.drafts.take(node);
        if self.drafts.rare(node).is_some() {
            return self.show_rare(scene, (pane, node), has_box, bindings);
        }
        let pane = self.pane_if_masked(scene, pane, node);
        if has_box {
            self.add_box(scene, pane, node);
        }
        self.add_label(scene, pane, node);
        self.show_children(scene, pane, node, bindings);
    }

    fn float_by_hand(&mut self, node: usize) {
        if self.edits.has_nodes && self.drafts.has_covers(node) {
            self.raise_relative_children(node);
        }
        if self.drafts.is_by_hand(node) || self.drafts.is_raised(node) {
            let floats = self.floats_by_hand(node);
            let floating = floats.then(|| self.draft_content(node));
            self.drafts.set_floating(node, floating);
        }
    }

    fn show_children(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        bindings: &mut Vec<Binding>,
    ) {
        let mut next = self.nodes.tree.first_child(node);
        while let Some(child) = next {
            next = self.nodes.tree.next_sibling(child);
            if self.drafts.is_waiting(child) {
                let pane = if self.masks.holds(child) {
                    self.open_shape(scene, node, child)
                } else {
                    pane
                };
                self.show_draft(scene, pane, child, bindings);
            } else if self.edits.aside.holds(child) {
                self.edits.carried.push(self.node_ref(child));
            }
        }
    }

    fn show_rare(
        &mut self,
        scene: &mut Scene,
        (mut pane, node): (usize, usize),
        has_box: bool,
        bindings: &mut Vec<Binding>,
    ) {
        let rare = self.drafts.take_rare(node).unwrap_or_default();
        if rare.is_over_app {
            pane = self.move_over_app(scene, node);
        } else if rare.floating.is_some() {
            pane = self.overlay_pane(scene, pane);
        }
        let (around, seal) = (pane, self.panes[pane].seal);
        if let Some(mut motion) = rare.motion {
            self.animate_layout_of(node, &mut motion);
            pane = self.add_motion(scene, pane, node, *motion, bindings);
        }
        if let Some(content) = rare.floating {
            pane = self.add_float(scene, node, [around, pane], content);
        }
        pane = self.pane_if_masked(scene, pane, node);
        if let Some(spec) = rare.decoration {
            let (at, border) = ((pane, node), rare.outer_border);
            self.add_decorated_box(scene, at, has_box, *spec, border, bindings);
        } else if has_box {
            self.add_box(scene, pane, node);
        }
        if let Some(handlers) = rare.handlers {
            self.add_handlers(node, *handlers, bindings);
        }
        if let Some(access) = rare.access {
            self.accessibility.describe(node, *access);
        }
        match rare.media.map(|media| *media) {
            Some(Media::Image(spec)) => {
                let layer = self.layer_for(scene, pane);
                self.add_picture((layer, pane, node), spec, bindings);
            }
            Some(Media::NativeView(view)) => {
                self.add_native_view(scene, pane, node, view);
            }
            Some(Media::Material(material)) => {
                self.add_material(scene, pane, node, material, bindings);
            }
            None => {}
        }
        self.add_label(scene, pane, node);
        if let Some(parts) = rare.parts {
            self.show_parts(node, *parts, bindings);
        }
        let dynamic = (rare.scroll, rare.show, rare.each);
        self.show_inside(scene, (pane, node), dynamic, bindings);
        if let Some(spec) = rare.field {
            self.add_field(node, *spec, bindings);
        }
        if rare.only_fades {
            self.panes[around].seal = seal.max(Seal::UnlessItSpreads);
        }
    }

    fn move_over_app(&mut self, scene: &mut Scene, node: usize) -> usize {
        if let Some(owner) = self.nodes.tree.parent(node) {
            self.nodes.tree.detach(node);
            self.own_overlay(owner, node);
            if !self.is_attached(owner) {
                return self.set_overlay_aside(scene, [owner, node]);
            }
        }
        let root = self.overlay_root(scene);
        self.nodes.tree.append(root.node, node);
        root.pane
    }

    fn show_inside(
        &mut self,
        scene: &mut Scene,
        (pane, node): (usize, usize),
        (mut scroll, region, keyed): DynamicParts,
        bindings: &mut Vec<Binding>,
    ) {
        let mut inside = pane;
        if scroll.is_some() || region.is_some() || keyed.is_some() {
            inside = self.open_pane(scene, scroll.is_some().then_some(node), pane);
            self.panes.of_node.set(node, inside);
            if let Some(owner) = self.owner_by_hand(node) {
                self.panes[inside].owner = Some(owner);
            }
        }
        if scroll.as_ref().is_some_and(|scroll| !scroll.only_clips) {
            self.first_layer(scene, inside);
            self.look.wait_for_scroll_view();
        }
        if let Some(scroll) = &mut scroll {
            self.set_scroll(inside, scroll, bindings);
        }
        if let Some(region) = region {
            let shown = ShowRegion::new(node, region.build, region.is_hidden);
            self.panes[inside].region = Some(Box::new(shown));
            bindings.push(Binding::Shown(inside, region.when));
        }
        if keyed.is_some() {
            let fixed = self.nodes.tree.children(node);
            let fixed = fixed.filter(|child| !self.masks.holds(*child)).collect();
            self.panes[inside].keyed = Some(Box::new(KeyedChildren::new(node, fixed)));
        }
        self.show_children(scene, inside, node, bindings);
        if let Some(scroll) = scroll {
            let colors = [scroll.indicator, scroll.indicator_across];
            if let Some(rows) = scroll.rows {
                self.add_rows(scene, (inside, node), rows, bindings);
            }
            self.renew_indicators(scene, inside, colors);
        }
        if let Some(EachSpec { list }) = keyed {
            bindings.push(Binding::Each(inside, list));
        }
    }

    pub(super) fn set_scroll(
        &mut self,
        pane: usize,
        spec: &mut ScrollSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let locked = std::mem::replace(&mut spec.locked, Prop::Fixed(false));
        let (is_locked, read) = locked.split(self.panes[pane].is_locked);
        self.lock_scroll(pane, is_locked);
        bindings.extend(read.map(|read| Binding::Locked(pane, read)));
        if spec.is_followed() {
            self.panes.follow(pane);
        }
        let inside = &mut self.panes[pane];
        inside.way.axis = spec.axis;
        if spec.goes_both_ways {
            let new = || Box::new(Way::new(spec.axis.other()));
            let across = inside.across.get_or_insert_with(new);
            across.renew_elastic(spec.elastic);
            across.stops = spec.stops.clone();
            across.position = spec.position_across;
        } else {
            inside.across = None;
        }
        inside.only_clips = spec.only_clips;
        inside.culls &= spec.rows.is_none();
        inside.way.renew_elastic(spec.elastic);
        inside.pull = spec.pull.map(|told| Pull::new(told, inside.pull.as_ref()));
        inside.way.stops = std::mem::take(&mut spec.stops);
        inside.end = spec.sticks_to_end.then(Box::default);
        inside.keyboard_dismiss = spec.keyboard_dismiss;
        inside.way.position = spec.position;
        inside.watches = spec.watches.as_slice().into();
        self.panes
            .set_insets_within(pane, spec.insets_within.take());
        let insets = spec.content_insets.take();
        let insets = insets.or_else(|| self.panes.insets_around(pane));
        let insets = insets.unwrap_or(Prop::Fixed(Insets::default()));
        let (insets, read) = insets.split(Insets::default());
        self.set_content_insets(pane, insets);
        bindings.extend(read.map(|read| Binding::ContentInsets(pane, read)));
        let told = [
            (spec.axis, spec.position),
            (spec.axis.other(), spec.position_across),
        ];
        let told = told.into_iter().filter_map(|(axis, to)| Some((axis, to?)));
        bindings.extend(told.map(|(axis, to)| Binding::Position(pane, axis, to)));
    }

    fn add_motion(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        mut spec: MotionSpec,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let opacity = spec.take_opacity();
        let screen = spec.screen.map(Presence::Screen);
        let presence = spec
            .transition
            .map(|transition| Presence::Transition(transition.away))
            .or(screen);
        if let Some(passage) = spec.transition {
            self.exits.transitions.insert(node, passage);
        }
        let turned = spec.scale.is_some() || spec.rotation.is_some() || spec.slide.is_some();
        let is_shifted = spec.offset.is_some() || spec.layout_shift.is_some();
        let is_seen_whole = opacity.is_none() && spec.clip_radius.is_none();
        let stays = !turned && !is_shifted && is_seen_whole && spec.map.is_none();
        if stays && spec.transition.is_none() {
            return pane;
        }
        let own = self.open_pane_of(scene, node, pane);
        self.panes[own].presence = presence;
        if turned {
            self.panes[own].transform_values = Some(BoxTransform::AT_REST);
        }
        let mut motions = Vec::new();
        match spec.offset {
            Some(Prop::Fixed(by)) => self.panes[own].offset = by,
            Some(Prop::Reactive(by)) => motions.push(Motion::Offset(by)),
            None => {}
        }
        match opacity {
            Some(Prop::Fixed(opacity)) => self.panes[own].opacity = opacity,
            Some(Prop::Reactive(opacity)) => motions.push(Motion::Opacity(opacity)),
            None => {}
        }
        match spec.scale.map(scaling) {
            Some(Ok(by)) => self.set_scale(own, by),
            Some(Err(motion)) => motions.push(motion),
            None => {}
        }
        match spec.rotation {
            Some(Prop::Fixed(radians)) => self.set_rotation(own, radians),
            Some(Prop::Reactive(radians)) => motions.push(Motion::Rotation(radians)),
            None => {}
        }
        match spec.slide {
            Some(Prop::Fixed(by)) => self.set_slide(own, by),
            Some(Prop::Reactive(by)) => motions.push(Motion::Slide(by)),
            None => {}
        }
        match spec.map.filter(|_| are_any_mapped()) {
            Some(Prop::Fixed(map)) => self.set_map(own, map),
            Some(Prop::Reactive(map)) => motions.push(Motion::Map(map)),
            None => {}
        }
        motions.extend(spec.clip_radius.map(Motion::ClipRadius));
        motions.extend(spec.layout_shift.map(Motion::Layout));
        motions.extend(spec.closed.map(Motion::Closed));
        if let Some(shared) = spec.shared {
            motions.push(self.share_element(node, shared, bindings));
        }
        if !motions.is_empty() {
            bindings.push(Binding::Motions(own, motions));
        }
        self.follow_in_pane(node, own);
        own
    }

    pub(super) fn add_handlers(
        &mut self,
        node: usize,
        mut handlers: Handlers,
        bindings: &mut Vec<Binding>,
    ) {
        if let Some(press) = handlers.take_press() {
            self.handlers.presses.insert(node, press);
        }
        if let Some(tap) = handlers.tap {
            self.handlers.taps.insert(node, tap);
        }
        if let Some(press) = handlers.press_outside {
            self.handlers.presses_outside.insert(node, press);
        }
        if let Some(hold) = handlers.long_press {
            self.handlers.long_presses.insert(node, hold);
        }
        if let Some(double) = handlers.double_tap {
            self.handlers.double_taps.insert(node, double);
        }
        if let Some(step) = handlers.step {
            self.handlers.steps.insert(node, step);
        }
        if !handlers.named_actions.is_empty() {
            let named_actions = &mut self.handlers.named_actions;
            named_actions.insert(node, handlers.named_actions);
        }
        if let Some(pan) = handlers.pan {
            self.handlers.pans.insert(node, pan);
        }
        if let Some(pan) = handlers.held_pan {
            self.handlers.held_pans.insert(node, pan);
        }
        if let Some(take) = handlers.inner_drag {
            self.handlers.inner_drags.insert(node, take);
        }
        if let Some(pinch) = handlers.pinch {
            self.handlers.pinches.insert(node, pinch);
        }
        if let Some(touch) = handlers.touch {
            self.handlers.touches.insert(node, touch);
        }
        if let Some(listener) = handlers.listener {
            self.handlers.listeners.insert(node, listener);
        }
        if handlers.contains_drags {
            self.handlers.drag_containers.insert(node);
        }
        match handlers.hit_test {
            Some(Prop::Fixed(finds)) => self.set_hit_test(node, finds),
            Some(Prop::Reactive(read)) => bindings.push(Binding::HitTest(node, read)),
            None => {}
        }
        for reference in handlers.references {
            reference.set(self.node_ref(node));
        }
        if !handlers.measured.is_empty() {
            self.nodes.measured.insert(node, handlers.measured);
            self.nodes.resized.push(node);
        }
    }

    pub(super) fn remove(&mut self, scene: &mut Scene, root: usize) {
        self.leave_shared_elements(root);
        self.nodes.tree.detach(root);
        self.overlays.disown(root);
        let (mut pending, mut drops_drafts) = (vec![root], false);
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            if let Some(pane) = self.panes.of_node.take(node) {
                self.close_pane(scene, pane);
            }
            if let Some(pane) = self.panes.moved.take(node) {
                self.close_pane(scene, pane);
            }
            self.close_shape(scene, node);
            let layer = self.remove_box(scene, node);
            if self.pictures.of_node.has(node) {
                self.remove_picture(scene, node);
            }
            if std::mem::take(&mut self.nodes.noted[node]) {
                self.remove_rare(scene, node);
                pending.extend(self.take_overlays(node));
            }
            if let Some(layer) = layer {
                self.leave_layer(scene, layer);
            }
            self.remove_label(scene, node);
            if self.drafts.is_waiting(node) {
                self.drop_draft(node);
                drops_drafts = true;
            }
            pending.extend(self.words_to_leave(node));
            self.forget_edits(node);
            self.free(node);
        }
        if drops_drafts {
            self.drafts.forget_what_was_dropped();
        }
        self.pending.regions |= !self.exits.departing.is_empty();
        self.pending.layout = true;
    }

    fn clear(&mut self, scene: &mut Scene) {
        if !self.panes.all.is_empty() {
            self.remove(scene, ROOT);
        }
        let mut old = self.take_all_but_drafts();
        std::mem::swap(&mut self.pictures.of_node, &mut old.pictures.of_node);
        self.pictures = old.pictures;
        self.pictures.of_node.forget_all();
        self.native_views = old.native_views;
        self.fields.revision = old.fields.revision;
        self.fields.keyboard_height = old.fields.keyboard_height;
        self.view = old.view;
        self.look.go_as_far_as(&old.look);
    }

    fn take_all_but_drafts(&mut self) -> Self {
        self.free_abandoned();
        let mut old = std::mem::take(self);
        self.labels.system = old.labels.system.take();
        self.labels.font = old.labels.font;
        self.mirror_app(old.is_app_mirrored());
        self.set_default_text_color(old.labels.default_color());
        if old.drafts.is_empty() {
            let newest = old.nodes.generations.iter().max();
            self.nodes.floor = newest.map_or(0, |newest| newest.wrapping_add(1));
        } else {
            self.take_drafts_from(&mut old);
        }
        old
    }

    pub(super) fn remove_handlers(&mut self, node: usize) {
        self.handlers.forget_gestures(node);
        take_of(&mut self.handlers.presses, node);
        take_of(&mut self.handlers.presses_outside, node);
        take_of(&mut self.handlers.links, node);
        take_of(&mut self.handlers.steps, node);
        take_of(&mut self.handlers.named_actions, node);
        self.handlers.drag_containers.remove(&node);
        take_of(&mut self.handlers.hit_tests, node);
        take_of(&mut self.nodes.measured, node);
    }

    fn remove_rare(&mut self, scene: &mut Scene, node: usize) {
        self.floats.remove(node);
        self.remove_decoration(scene, node);
        self.remove_field(scene, node);
        self.remove_native_view(scene, node);
        self.accessibility.forget(node);
        self.remove_handlers(node);
        self.end_layout_animation(node);
        take_of(&mut self.exits.transitions, node);
    }
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    reset();
    mount_root(scene, root);
}

pub(crate) fn mount_root(scene: &mut Scene, root: Element) {
    let mut root = root.filling_window();
    let field = root.extract_field();
    let bindings = with(|host| {
        host.reserve_root();
        host.write_draft(ROOT, &mut root, field);
        host.open_root_pane(scene);
        host.pending.layout = true;
        host.panes.mounting = owner();
        host.edits.app = owner();
        let bindings = host.mount_draft(scene, 0, ROOT, None);
        host.panes.mounting = None;
        bindings
    });
    bind(bindings);
}

pub(crate) fn clear(scene: &mut Scene) {
    with(|host| host.clear(scene));
    for layer in scene.order().to_vec() {
        scene.remove_layer(layer);
    }
}

pub(crate) fn reset() {
    with(|host| {
        let old = host.take_all_but_drafts();
        host.waker = old.waker;
        if let Some(text) = &mut host.labels.system {
            text.leave_scene();
        }
    });
}
