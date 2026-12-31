//! The flush: runs the layout and moves in the scene what changed.

use aratu_scene::{Rect, Scene};
use aratu_shell::trace::in_span;

use super::baking::{is_baked, unbake};
use super::culling::CulledItem;
use super::dynamic::run_deferred;
use super::end_lag::laggards;
use super::environment::set_display_scale;
use super::exits::{Animations, animate_in, animate_out};
use super::keyed_rows::refresh_keys;
use super::less_motion::{judge_if_asked, note_started};
use super::nodes::{ROOT, Reach, Touched};
use super::reveal::Reveal;
use super::row_anchor::take_anchors;
use super::row_kinds::refresh_kinds;
use super::rows::recycle;
use super::scrolling::publish_signals;
use super::shared_elements::start_flights;
use super::sight::tell_sight;
use super::{Host, keeping_rest, read, with};
use crate::animation::spring_to_rest;
use crate::{clock, work};

const MAX_LINE_THICKNESS: f32 = 8.0;
const SETTLE_FRAMES: u8 = 2;
const MOST_PASSES: usize = 8;

#[derive(Default)]
pub(super) struct PendingWork {
    pub(super) layout: bool,
    pub(super) scroll: bool,
    pub(super) regions: bool,
    pub(super) lifted: bool,
    pub(super) unculled: Vec<CulledItem>,
}

impl Host {
    fn begin_flush(&mut self, view: (f32, f32, f32)) -> bool {
        let is_due = !self.rests(view);
        if is_due {
            self.look.begin_frame();
            self.pictures.takes_decoded = true;
        }
        is_due
    }

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
        self.free_abandoned();
        self.panes.drop_closed();
        if self.has_shapes_to_take_back() {
            self.ask_for_pictures_of_shapes();
        }
        if self.panes.all.is_empty() {
            self.pending.layout = false;
            return 0;
        }
        self.compact_if_due(clock::now());
        let mut placed = 0;
        if self.view != (width, height, scale) {
            self.place_every_pane();
        }
        if self.pending.layout || self.view != (width, height, scale) {
            let rescaled = self.view.2 != scale;
            self.exits.still = self.view != (width, height, scale);
            if self.exits.still {
                self.fields.revealing = Reveal::Field;
            }
            self.view = (width, height, scale);
            if rescaled {
                self.place_rows_again();
            }
            if self.mirror.is_turned {
                self.place_every_pane();
            }
            self.pending.lifted = false;
            in_span(c"layout", || {
                self.settle_layout();
            });
            let everything = rescaled || self.mirror.is_turned;
            placed = in_span(c"place", || self.place(scene, scale, everything));
            self.mirror.is_turned = false;
            self.exits.still = false;
            self.pending.scroll = true;
        } else if std::mem::take(&mut self.pending.lifted) {
            placed = self.place(scene, scale, false);
        }
        self.pile_floats(scene);
        self.reveal_writing();
        let moved = std::mem::take(&mut self.pending.scroll);
        if moved {
            self.apply_panes(scene, scale);
        }
        let has_unculled = !self.pending.unculled.is_empty() || self.look.is_due;
        if moved || has_unculled || !self.motions.glides.is_empty() {
            in_span(c"light", || self.update_culling(scene, scale));
        }
        for index in self.labels.recolored.drain(..) {
            let label = self.labels.all[index].as_ref();
            let Some(label) = label.filter(|label| !label.paragraph.has_spans()) else {
                continue;
            };
            let Some(place) = self.labels.spots[index].place else {
                continue;
            };
            let glyphs = &mut scene[place.layer].glyphs;
            for glyph in &label.glyphs {
                if let Some(mut style) = glyphs.style(glyph.slot) {
                    style.color = label.paragraph.color();
                    glyphs.set_style(glyph.slot, style);
                }
            }
        }
        let mut restyled = std::mem::take(&mut self.boxes.changed_styles);
        for node in restyled.drain(..) {
            if let Some((layer, quad)) = self.boxes.quads[node] {
                let style = self.shown_style(scene, node);
                scene[layer].quads.set_style(quad, style);
            }
        }
        self.boxes.changed_styles = restyled;
        for node in std::mem::take(&mut self.boxes.changed_decorations) {
            self.repaint_decoration(scene, node);
            self.place_box(scene, node, scale);
            self.place_native_view(scene, node, scale);
        }
        for at in 0..self.pictures.changed.len() {
            self.cull_item(scene, CulledItem::Image(self.pictures.changed[at]), scale);
        }
        self.pictures.changed.clear();
        if self.is_due_to_sharpen(clock::now()) {
            self.sharpen(scene, scale);
        }
        self.pictures.forget_given_back(scene);
        self.start_preloads(scene, scale);
        if std::mem::take(&mut self.pictures.takes_decoded) {
            self.take_decoded(scene, scale);
            if self.pictures.has_any_that_moves() {
                self.show_next_frames(scene);
            }
        }
        self.follow_pictures(scene, scale);
        self.forget_old_sketches(scene);
        self.place_fields(scene, scale);
        self.place_focus_ring(scene, scale);
        self.tell_masks(scene);
        placed
    }

    // What is clipped along a picture that is whole in its element waits for the size of the image.
    fn follow_pictures(&mut self, scene: &mut Scene, scale: f32) {
        while std::mem::take(&mut self.pictures.reframed) {
            self.place_every_pane();
            self.apply_panes(scene, scale);
            self.update_culling(scene, scale);
        }
    }

    pub(super) fn settle_layout(&mut self) {
        loop {
            self.pending.layout = false;
            self.lay_out();
            self.measure_rows();
            if !self.pending.layout {
                return;
            }
        }
    }

    fn may_start_something(&self) -> bool {
        let has_new_rows = !(self.lists.without_key.is_empty() && self.lists.rekeyed.is_empty());
        has_new_rows
            || self.pending.lifted
            || self.exits.may_animate()
            || self.shared.may_fly()
            || self.motions.may_retry
    }

    fn moves_panes(&self, width: f32, height: f32, scale: f32) -> bool {
        let resized = self.view != (width, height, scale);
        resized
            || self.pending.layout
            || self.pending.lifted
            || self.pending.scroll
            || self.pending.regions
            || self.has_shapes_to_take_back()
    }

    fn place(&mut self, scene: &mut Scene, scale: f32, everything: bool) -> usize {
        if self.mirror.was_any {
            self.place_nodes::<true>(scene, scale, everything)
        } else {
            self.place_nodes::<false>(scene, scale, everything)
        }
    }

    fn place_nodes<const MAY_BE_MIRRORED: bool>(
        &mut self,
        scene: &mut Scene,
        scale: f32,
        everything: bool,
    ) -> usize {
        let mut placed = 0;
        let tells_sizes = !self.nodes.measured.is_empty();
        let looks_closer = std::mem::take(&mut self.nodes.has_rearranged) || everything;
        let mut pending = std::mem::take(&mut self.nodes.pending);
        for target in std::mem::take(&mut self.nodes.in_place) {
            if !self.is_alive(target) {
                continue;
            }
            if self.is_walked(target.node) {
                pending.push(target.node);
            } else {
                self.nodes.in_place.push(target);
            }
        }
        pending.extend(self.exiting_nodes());
        pending.extend(self.overlays.root_node());
        pending.push(0);
        while let Some(node) = pending.pop() {
            let [x, y, w, h] = self.nodes.tree.rect(node);
            let (parent, [x, y]) = match self.exiting_origin(node) {
                Some((container, place)) => (Some(container), place),
                None => (self.nodes.tree.parent(node), [x, y]),
            };
            let origin = parent.map_or(Rect::default(), |parent| self.nodes.frames[parent]);
            let [across, down] = self.nodes.lifts[node];
            let mut frame = Rect::new(origin.x + x + across, origin.y + y + down, w, h);
            if MAY_BE_MIRRORED {
                frame = self.placed_in(parent, frame);
            }
            if !self.exits.layout_animations.is_empty() {
                self.animate_from_last(scene, node, [x, y], frame);
            }
            let before = self.nodes.frames[node];
            let around = parent.map_or(Reach::Itself, |parent| self.nodes.reach[parent]);
            let is_new = self.nodes.reach[node] == Reach::Unplaced;
            let is_reached = is_new || around != Reach::Itself;
            let is_touched = self.nodes.touched[node] != Touched::No;
            let is_due = looks_closer && (everything || self.nodes.tree.take_rearranged(node));
            if !(is_due || is_reached || is_touched || frame != before) {
                continue;
            }
            placed += 1;
            self.nodes.frames[node] = frame;
            let is_resized = || (frame.w, frame.h) != (before.w, before.h);
            if tells_sizes && (is_new || is_resized()) {
                self.nodes.note_size(node);
            }

            let corner = [frame.x, frame.y].map(|side| (side * scale).round() / scale);
            let has_panes = self.panes.are_any_of(node);
            let has_moved = has_panes && self.panes.set_corner(node, corner);
            self.pending.scroll |= has_moved;
            let has_corner = has_panes && self.panes.has_corner(node);
            let is_carried = around == Reach::All && !has_corner;
            let reach = if has_moved || is_carried {
                Reach::All
            } else if !is_resized() {
                Reach::Itself
            } else if is_new || is_due {
                Reach::Children
            } else if (frame.x, frame.y, frame.w) == (before.x, before.y, before.w) && !is_touched {
                self.reach_of_taller(node)
            } else {
                Reach::Children
            };
            self.nodes.reach[node] = reach;
            self.nodes.touched[node] = Touched::No;
            if reach != Reach::Outside {
                let first = pending.len();
                pending.extend(self.nodes.tree.children(node));
                pending[first..].reverse();
            }
            self.place_box(scene, node, scale);
            if self.nodes.noted[node] {
                self.place_native_view(scene, node, scale);
                self.floats.note_placed(node);
            }
            if MAY_BE_MIRRORED {
                self.turn_looks(scene, node);
            }
            if let Some(label) = self.labels.of_node.get(node) {
                let is_new_in_it = MAY_BE_MIRRORED || is_new || is_due || is_touched;
                let only_moves = !is_new_in_it && !is_resized();
                if !(only_moves && self.take_label_along(label, frame, scale)) {
                    self.place_label_of::<MAY_BE_MIRRORED>(node, label, scale);
                }
                self.place_item(scene, CulledItem::Text(label), scale);
            }
            if self.pictures.of_node.get(node).is_some() {
                self.place_item(scene, CulledItem::Image(node), scale);
            }
            if has_panes {
                self.follow_placed(node, frame != before);
            }
        }
        self.nodes.pending = pending;
        placed
    }

    fn place_label_of<const MAY_BE_MIRRORED: bool>(
        &mut self,
        node: usize,
        label: usize,
        scale: f32,
    ) {
        let [left, top, w, h] = self.nodes.tree.content_rect(node);
        let element = self.nodes.frames[node];
        let mut content = Rect::new(element.x + left, element.y + top, w, h);
        if MAY_BE_MIRRORED {
            content = self.placed_in(Some(node), content);
        }
        self.place_label(label, (element, content), scale);
    }

    #[inline(never)]
    fn reach_of_taller(&self, node: usize) -> Reach {
        if self.nodes.tree.is_the_same_at_any_height(node) {
            Reach::Outside
        } else {
            Reach::Children
        }
    }

    fn is_walked(&self, node: usize) -> bool {
        let top = self.ancestors(Some(node)).last();
        let mut tops = self.exiting_nodes().chain(self.overlays.root_node());
        top == Some(ROOT) || tops.any(|walked| top == Some(walked))
    }

    fn place_item(&mut self, scene: &mut Scene, thing: CulledItem, scale: f32) {
        if self.is_never_culled(self.pane_with(thing)) {
            self.cull_item(scene, thing, scale);
        } else {
            self.pending.unculled.push(thing);
        }
    }
}

pub(super) fn intersection(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

pub(super) fn snap(frame: Rect, scale: f32) -> Rect {
    snap_from([0.0, 0.0], frame, scale)
}

pub(super) fn snap_from(corner: [f32; 2], frame: Rect, scale: f32) -> Rect {
    let side = |corner: f32, from: f32, length: f32| {
        let edge = |value: f32| (value * scale).round();
        let (start, end, pixels) = (edge(from), edge(from + length), length * scale);
        let start = if pixels > 0.0 && pixels < MAX_LINE_THICKNESS {
            end - pixels.round().max(1.0)
        } else {
            start
        };
        ((start - edge(corner)) / scale, (end - start) / scale)
    };
    let (x, w) = side(corner[0], frame.x, frame.w);
    let (y, h) = side(corner[1], frame.y, frame.h);
    Rect { x, y, w, h }
}

pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    let placed = flush_if_due(scene, width, height, scale);
    work::end_frame();
    placed
}

fn flush_if_due(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    let is_due = keeping_rest(|host| host.begin_flush((width, height, scale)));
    if !is_due {
        return 0;
    }
    set_display_scale(scale);
    publish_signals(false);
    if is_baked() && read(|host| host.moves_panes(width, height, scale)) {
        unbake();
        with(|host| host.motions.skip_frames = SETTLE_FRAMES);
    }
    let mut placed = 0;
    let has_settled = (0..MOST_PASSES).any(|_| {
        placed += settle(scene, width, height, scale);
        !changes_late(scene)
    });
    with(|host| {
        let now = clock::now();
        let next_fade = host.fade_indicators(scene, now);
        host.look.end_frame();
        host.lists.renewed.clear();
        if !host.lists.searching.is_empty() {
            host.end_search();
        }
        host.come_to_rest(now, next_fade);
        host.wake_as_sight_changes(scene, now);
        if let Some(hooks) = host.fields.hooks {
            (hooks.follow)(host);
        }
        if !has_settled {
            host.give_up();
        }
    });
    placed
}

fn settle(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    let mut placed = 0;
    loop {
        while read(|host| host.pending.regions || host.edits.are_pending()) {
            run_deferred(scene, |host, scene, wanted| {
                host.apply_edits(scene, wanted);
                if host.pending.regions {
                    host.update_regions(scene, wanted);
                }
            });
        }
        placed += flush_host(scene, width, height, scale);
        refresh_kinds();
        if !recycle(scene) {
            return placed;
        }
    }
}

fn flush_host(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    let mut flush = |host: &mut Host| host.flush(scene, width, height, scale);
    let placed = with(|host| host.lists.anchored.is_empty().then(|| flush(host)));
    placed.unwrap_or_else(|| {
        take_anchors();
        with(flush)
    })
}

// What the new places start or tell, which may move them again.
fn changes_late(scene: &mut Scene) -> bool {
    let has_started = read(Host::may_start_something) && {
        refresh_keys();
        start_animations() || start_flights(scene) || retry_tracks()
    };
    has_started || publish_signals(true) || tell_sight(scene)
}

// Returns whether something is not where it was placed.
fn start_animations() -> bool {
    let (is_lifted, animations) = with(|host| {
        host.animate_rows();
        let animates = host.exits.are_pending();
        let animations = animates.then(|| host.exits.take_animations());
        host.exits.sprung.clear();
        (host.pending.lifted, animations)
    });
    let Some(mut animations) = animations else {
        return is_lifted;
    };
    animations.forget_what_is_gone();
    let Animations {
        mut shifted,
        coming,
        leaving,
        sprung,
    } = animations;
    shifted.extend(laggards(sprung));
    let animates = !(shifted.is_empty() && coming.is_empty() && leaving.is_empty());
    if animates {
        spring_to_rest(&shifted);
        note_started();
        animate_in(coming);
        animate_out(leaving);
    }
    animates || is_lifted
}

fn retry_tracks() -> bool {
    let retries = with(|host| std::mem::take(&mut host.motions.may_retry));
    if retries {
        unbake();
        judge_if_asked();
    }
    retries
}
