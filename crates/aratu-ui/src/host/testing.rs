use std::time::{Duration, Instant};

use aratu_render::{ChangeTracker, SceneChanges, Viewport};
use aratu_scene::{Clip, LayerId, MaskPart, Rect, Scene};
use aratu_shell::{Key, Modifiers, Pointer};

use super::coordinates::PLACED;
use super::fields::order::LOOKED_AT;
use super::flush::flush;
use super::gestures::drags::DragOutcome;
use super::gestures::{Finger, LiftOutcome, finger_down, finger_move, finger_up};
use super::handles::HandleStyle;
use super::pane_order::ASKED;
use super::pane_order::moving::ARRANGED;
use super::scrolling::advance_inertia;
use super::travel::ENDS_FOUND;
use super::way::BOTH_AXES;
use super::{Host, access, culling, read, with};
use crate::{Node, clock};

pub(crate) fn press(scene: &mut Scene, x: f32, y: f32) -> bool {
    pointer_down(scene, x, y, true, 0.0);
    pointer_up(scene, x, y, 0.1).focuses_field
}

pub(crate) fn caret_at(byte: usize) -> Rect {
    read(|host| {
        let node = *host.fields.by_node.keys().next().expect("a field");
        let (layer, line) = host.caret_line(node, byte.into()).expect("its text");
        let pane = host.panes.of_layer.get(layer).expect("its pane");
        host.to_window_rect(pane, line)
    })
}

pub(crate) fn set_handle_style(manner: HandleStyle) {
    with(|host| host.fields.handles.style = manner);
}

pub(crate) fn weigh_letters_as_android() {
    let mut platform = aratu_shell::text_platform();
    platform.letter_gamma = Some(1.4);
    with(|host| {
        host.text();
        let text = host.labels.system.take().expect("it was asked for");
        host.labels.system = Some(text.with_platform(platform));
    });
}

pub(crate) fn set_reads_ahead(on: bool) {
    access::READS_AHEAD.set(on);
}

pub(crate) fn set_culling(on: bool) {
    culling::CULLING.set(on);
}

pub(crate) fn next_blink() -> Option<Instant> {
    read(|host| host.next_blink(clock::now()))
}

pub(crate) fn next_glide_event() -> Option<Instant> {
    read(|host| host.next_glide_event(clock::now()))
}

pub(crate) fn next_indicator_fade() -> Option<Instant> {
    read(Host::next_indicator_fade)
}

pub(crate) fn next_autoscroll() -> Option<Instant> {
    read(Host::next_autoscroll)
}

pub(crate) fn last_pictures() -> usize {
    read(|host| host.pictures.last_sketches.len())
}

pub(crate) fn next_release() -> Option<Instant> {
    read(Host::next_release)
}

pub(crate) fn compact_due() -> Option<Instant> {
    read(Host::compact_due)
}

pub(crate) fn compact_if_sparse() {
    with(|host| {
        host.compact_if_due(clock::now());
        host.compact_if_due(clock::now() + Duration::from_secs(2));
    });
}

pub(crate) fn is_behind() -> bool {
    read(|host| host.look.is_behind)
}

pub(crate) fn is_anything_leaving() -> bool {
    read(|host| host.exiting_nodes().next().is_some())
}

pub(crate) fn mounted_rows() -> Vec<usize> {
    read(|host| {
        let rows = host.panes.all.iter().filter_map(|pane| pane.rows.as_ref());
        let rows = rows.flat_map(|rows| &rows.mounted);
        rows.map(|row| row.shown_index).collect()
    })
}

pub(crate) fn nodes_under(scene: &Scene, [x, y]: [f32; 2]) -> Vec<Node> {
    read(|host| {
        let around = host.ancestors(host.node_at(scene, x, y));
        around.map(|node| Node(host.node_ref(node))).collect()
    })
}

// What each row of the only list shows, and where it is in the window, from the first in sight on.
pub(crate) fn rows_in_sight() -> Vec<(usize, Rect)> {
    read(|host| {
        let mut lists = host.panes.all.iter();
        let list = lists.find_map(|pane| pane.node.zip(pane.rows.as_ref()));
        let (list, rows) = list.expect("a list");
        let place = |node: usize| {
            let frame = host.nodes.frames[node];
            host.to_window_rect(host.pane_of(node), frame)
        };
        let view = place(list);
        let shown = rows.mounted.iter();
        let shown = shown.map(|row| (row.shown_index, place(row.node)));
        let is_in_sight = |(_, row): &(usize, Rect)| culling::overlap(*row, view);
        let mut shown: Vec<_> = shown.filter(is_in_sight).collect();
        shown.sort_unstable_by_key(|(index, _)| *index);
        shown
    })
}

pub(crate) fn rewind_fields() {
    with(Host::rewind_fields);
}

pub(crate) fn show_thumbs(scene: &mut Scene) {
    with(|host| host.show_indicators(scene));
}

pub(crate) fn sharpen_now(scene: &mut Scene) {
    with(|host| {
        if host.motions.sharpen_at.is_some() {
            host.sharpen(scene, host.view.2);
        }
    });
}

pub(crate) fn fade_thumbs_after(scene: &mut Scene, wait: std::time::Duration) {
    with(|host| {
        host.fade_indicators(scene, clock::now() + wait);
    });
}

pub(crate) fn coast(dt: f32) -> bool {
    advance_inertia(dt, None)
}

pub(crate) fn scrolled(node: Node) -> Option<[f64; 2]> {
    read(|host| {
        let pane = &host.panes[host.scroller_of(node.0)?];
        let along = |axis| pane.way_along(axis).map_or(0.0, |way| way.scrolled);
        Some(BOTH_AXES.map(along))
    })
}

pub(crate) fn scroll(node: Node, by: [f32; 2]) {
    with(|host| {
        let Some(pane) = host.scroller_of(node.0) else {
            return;
        };
        for (axis, by) in BOTH_AXES.into_iter().zip(by) {
            host.scroll(pane, axis, by);
        }
    });
}

pub(crate) fn laid_out_size(node: Node) -> [f32; 2] {
    read(|host| {
        let Rect { w, h, .. } = host.nodes.frames[node.0.node];
        [w, h]
    })
}

pub(crate) fn has_box(node: Node) -> bool {
    read(|host| host.boxes.quads[node.0.node].is_some())
}

pub(crate) fn has_pane(node: Node) -> bool {
    read(|host| host.panes.moved.get(node.0.node).is_some())
}

// Where an element paints: a text may be larger than the element.
pub(crate) fn painted_frame(node: Node) -> Rect {
    read(|host| {
        let node = node.0.node;
        let label = host.labels.of_node.get(node);
        let words = label.map(|label| host.labels.spots[label].bounds);
        let own = host.nodes.frames[node];
        let whole = words.map_or(own, |words| own.union(words));
        host.to_window_rect(host.pane_of(node), whole)
    })
}

// Whether a layer is in anything that is turned, also when a turn back leaves it upright.
pub(crate) fn is_turned(layer: LayerId) -> bool {
    read(|host| {
        let outward = |pane: &usize| (*pane != 0).then(|| host.panes[*pane].parent);
        let mut around = std::iter::successors(host.panes.of_layer.get(layer), outward);
        around.any(|pane| {
            let turn = host.panes[pane].transform_values;
            turn.is_some_and(|turn| turn.radians != 0.0)
        })
    })
}

// The first element whose box is painted under one that it is in and overlaps, and that one.
pub(crate) fn sunken_box(scene: &Scene) -> Option<[Node; 2]> {
    read(|host| {
        let place = |(layer, quad)| {
            let mut order = scene.order().iter();
            (order.position(|other| *other == layer), quad)
        };
        let boxes = host.boxes.quads.iter().enumerate();
        let has_area = |node: &usize| host.nodes.frames[*node].w * host.nodes.frames[*node].h > 0.0;
        let boxes = boxes.filter(|(node, _)| has_area(node));
        let mut boxes = boxes.filter_map(|(node, own)| Some((node, place((*own)?))));
        let frame = |node: usize| {
            let pane = &host.panes[host.pane_of(node)];
            let ([x, y], own) = (pane.place.offset, host.nodes.frames[node]);
            let clip = pane.place.clip_rect();
            (own.at(own.x + x, own.y + y), pane.place.transform, clip)
        };
        let overlaps = |one: usize, other: usize| {
            let ((one, by, clip), (other, by_other, inner)) = (frame(one), frame(other));
            let is_turned = by.matrix[1] != 0.0 || by_other.matrix[1] != 0.0;
            if is_turned && inner.is_some() {
                return None;
            }
            let both = if by == by_other {
                by.bounds(one.intersection(other)?)
            } else {
                let both = by.bounds(one).intersection(by_other.bounds(other))?;
                Some(both).filter(|_| !is_turned)?
            };
            let clips = clip.into_iter().chain(inner);
            clips.into_iter().try_fold(both, Rect::intersection)
        };
        boxes.find_map(|(node, own)| {
            let around = host.ancestors(host.nodes.tree.parent(node));
            let mut around = around.take_while(|at| !host.masks.holds(*at));
            let is_over = |around: &usize| host.boxes.quads[*around].map(place) > Some(own);
            let around = around.find(|at| is_over(at) && overlaps(*at, node).is_some())?;
            Some([node, around].map(|node| Node(host.node_ref(node))))
        })
    })
}

pub(crate) fn layer_out_of_its_scroll_view(scene: &Scene) -> Option<LayerId> {
    let is_out = |layer: &&LayerId| {
        let is_seen = scene[**layer].placement().opacity > 0.0;
        let Some(view) = scene.scroll_view(**layer).filter(|_| is_seen) else {
            return false;
        };
        let [own, around] = [**layer, view.base].map(|layer| scene[layer].clip());
        let is_inside = |around: Clip| {
            let cut = own.map(|own| (own.rect, own.within(&around).rect));
            cut.is_some_and(|(own, cut)| (own.w - cut.w).max(own.h - cut.h) < 0.01)
        };
        !scene.order().contains(&view.base) || !around.is_some_and(is_inside)
    };
    scene.order().iter().find(is_out).copied()
}

pub(crate) fn placed_panes() -> usize {
    PLACED.get()
}

pub(crate) fn arranged_layers() -> usize {
    ARRANGED.get()
}

pub(crate) fn looked_at_for_fields() -> usize {
    LOOKED_AT.get()
}

pub(crate) fn ends_found() -> usize {
    ENDS_FOUND.get()
}

pub(crate) fn layers_asked_for_their_pane() -> usize {
    ASKED.get()
}

pub(crate) fn followed_scrollers() -> usize {
    read(|host| host.panes.followed.len())
}

pub(crate) fn rests() -> bool {
    read(|host| host.rests(host.view))
}

pub(crate) fn expect_a_skipped_flush_to_change_nothing(scene: &mut Scene) {
    let is_time_held = clock::is_overridden();
    clock::set_override(Some(clock::now()));
    if rests() {
        flush_what_rests(scene);
    }
    if !is_time_held {
        clock::set_override(None);
    }
}

fn flush_what_rests(scene: &mut Scene) {
    let (width, height, scale) = view();
    let mark_clean = |scene: &mut Scene| {
        let viewport = Viewport {
            width: (width * scale) as u32,
            height: (height * scale) as u32,
            scale,
        };
        let mut changes = SceneChanges::default();
        ChangeTracker::default().collect(scene, viewport, clock::now(), &mut changes);
    };
    mark_clean(scene);
    with(|_| ());
    let placed = flush(scene, width, height, scale);
    assert_eq!(
        (placed, scene.is_dirty()),
        (0, false),
        "a flush was skipped"
    );
}

pub(crate) fn view() -> (f32, f32, f32) {
    read(|host| host.view)
}

pub(crate) fn pass(by: std::time::Duration) {
    with(|host| host.age_glides(by));
}

pub(crate) fn bare_for(wait: std::time::Duration) -> usize {
    read(|host| host.empty_steps(wait))
}

pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let pointer = if touch {
        Pointer::Touch(0)
    } else {
        Pointer::Mouse
    };
    finger_down(scene, pointer, [x, y], now)
}

fn only_pointer() -> Pointer {
    read(|host| host.pointers.fingers.last().map(|finger| finger.pointer)).unwrap_or(Pointer::Mouse)
}

pub(crate) fn pointer_move(x: f32, y: f32, now: f64) {
    finger_move(only_pointer(), [x, y], now);
}

pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, now: f64) -> LiftOutcome {
    finger_up(scene, only_pointer(), [x, y], now)
}

pub(crate) fn drag_begin(scene: &Scene, x: f32, y: f32, at: f64) -> bool {
    with(|host| {
        let mut finger = Finger::new(Pointer::Touch(0), [x, y], at);
        finger.hit = host.node_at(scene, x, y);
        let stopped = host.stop_scroll_under(&finger);
        let has_stopped = stopped.is_some();
        finger.drag = stopped.or_else(|| host.start_drag(finger.hit, [x, y], true, at));
        host.pointers.fingers = vec![Box::new(finger)];
        has_stopped
    })
}

pub(crate) fn drag_move(x: f32, y: f32, at: f64) -> bool {
    with(|host| {
        let Some(mut finger) = host.pointers.fingers.pop() else {
            return false;
        };
        finger.at = [x, y];
        let moved = host.drag_move(&mut finger, at);
        host.pointers.fingers.push(finger);
        moved != DragOutcome::Nothing
    })
}

pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| {
        let finger = host.pointers.fingers.pop();
        host.drag_end(finger.and_then(|finger| finger.drag), at)
            .is_scrolling
    })
}

pub(crate) fn copied() -> Option<String> {
    let copy = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    with(|host| host.apply_key(Key::Character('c'), copy).copy)
}

fn about_pane(host: &Host, pane: usize, name: &impl Fn(usize) -> String) -> String {
    let it = &host.panes[pane];
    let is_overlay = host.panes[it.parent].overlay == Some(pane);
    let own = match (it.node, it.carried) {
        (Some(node), _) => format!("inside {}", name(node)),
        (_, Some(node)) => format!("of {}", name(node)),
        _ if is_overlay => "overlay".into(),
        _ => String::new(),
    };
    let (parent, at, opacity) = (it.parent, it.place.offset, it.place.opacity);
    format!("pane {pane} in {parent} {own} at {at:?} faded {opacity}")
}

pub(crate) fn layers_of(scene: &Scene, name: impl Fn(Node) -> String) -> String {
    read(|host| {
        let name = |node: usize| name(Node(host.node_ref(node)));
        let layers = scene.order().iter().map(|layer| {
            let pane = host.panes.of_layer.get(*layer);
            let pane = pane
                .map(|pane| about_pane(host, pane, &name))
                .unwrap_or_default();
            let boxes = host.boxes.quads.iter().enumerate();
            let boxes = boxes.filter(|(_, own)| own.is_some_and(|(at, _)| at == *layer));
            let boxes: Vec<_> = boxes.map(|(node, _)| name(node)).collect();
            let (at, boxes) = (layer.index(), boxes.join(" "));
            let clip = scene[*layer].clip().map(|clip| {
                let radii = clip.round_corners().map(|round| round.radius);
                let Rect { x, y, w, h } = clip.rect;
                ([x, y, w, h], radii.collect::<Vec<_>>())
            });
            let masking = scene.masking(*layer);
            let part = |part: MaskPart| {
                let name = if part.is_shape { "shape" } else { "content" };
                format!(" {name} of mask {}", part.base.index())
            };
            let masks = [masking.within, masking.around].into_iter().flatten();
            let masks: String = masks.map(part).collect();
            format!("layer {at} {pane} clip {clip:?} boxes {boxes}{masks}")
        });
        let texts = host.labels.of_node.iter().enumerate();
        let texts = texts.filter_map(|(node, label)| {
            let label = label?;
            let (spot, label) = (&host.labels.spots[label], host.labels.all[label].as_ref()?);
            let area = spot.place.map(|place| host.panes[place.pane].drawn_area);
            let (all, bounds) = (label.paragraph.rows(), spot.bounds);
            let rows = &label.rows;
            Some(format!(
                "text {} {bounds:?} rows {rows:?} of {all} in {area:?}",
                name(node)
            ))
        });
        let waiting = host.panes.all.iter().enumerate();
        let waiting = waiting.filter_map(|(pane, it)| {
            let about = about_pane(host, pane, &name);
            Some(format!("{about} waits on {:?}", it.waits_on?))
        });
        layers
            .chain(texts)
            .chain(waiting)
            .collect::<Vec<_>>()
            .join("\n")
    })
}
