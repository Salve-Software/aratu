//! What only tests ask of the host.

use aratu_scene::{Rect, Scene};
use aratu_shell::Pointer;

use super::gestures::drags::Moved;
use super::gestures::{Finger, Lifted, finger_down, finger_move, finger_up};
use super::handles::Manner;
use super::scrolling::coast_for;
use super::{Host, light, with};
use crate::clock;

/// A finger that touches a point for a moment.
pub(crate) fn press(scene: &mut Scene, x: f32, y: f32) -> bool {
    pointer_down(scene, x, y, true, 0.0);
    pointer_up(scene, x, y, 0.1).field
}

/// Where a caret at a byte of the only field is, in the window.
pub(crate) fn caret_at(byte: usize) -> Rect {
    with(|host| {
        let node = *host.fields.by_node.keys().next().expect("a field");
        let (layer, line) = host.line_at(node, byte.into()).expect("its text");
        host.shown_rect(host.panes.of_layer[&layer], line)
    })
}

pub(crate) fn set_manner(manner: Manner) {
    with(|host| host.fields.handles.manner = manner);
}

/// Whether elements mounted from now on, on this thread, leave what is out of sight out of the scene.
pub(crate) fn set_culling(on: bool) {
    light::CULLING.set(on);
}

/// Scrolls what is in each field back to its start, as it is in one just mounted.
pub(crate) fn rewind_fields() {
    with(Host::rewind_fields);
}

pub(crate) fn show_thumbs() {
    with(Host::show_thumbs);
}

/// Makes what grown panes show for their size now, as it is once they have rested a while.
pub(crate) fn sharpen_now(scene: &mut Scene) {
    with(|host| {
        if host.motions.sharpen_at.is_some() {
            host.sharpen(scene, host.view.2);
        }
    });
}

/// Fades the scroll indicators as if some time had passed since the last flush.
pub(crate) fn fade_thumbs_after(scene: &mut Scene, wait: std::time::Duration) {
    with(|host| host.fade_thumbs(scene, clock::now() + wait));
}

pub(crate) fn coast(dt: f32) -> bool {
    coast_for(dt)
}

/// The size of the view the last flush was for, and its pixels in a point.
pub(crate) fn view() -> (f32, f32, f32) {
    with(|host| host.view)
}

pub(crate) fn pass(by: std::time::Duration) {
    with(|host| host.pass(by));
}

pub(crate) fn bare_for(wait: std::time::Duration) -> usize {
    with(|host| host.bare_for(wait))
}

/// The only pointer of a test, which goes down.
pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let pointer = if touch {
        Pointer::Touch(0)
    } else {
        Pointer::Mouse
    };
    finger_down(scene, pointer, [x, y], now)
}

fn only_pointer() -> Pointer {
    with(|host| host.pointers.fingers.last().map(|finger| finger.pointer)).unwrap_or(Pointer::Mouse)
}

pub(crate) fn pointer_move(x: f32, y: f32, now: f64) {
    finger_move(only_pointer(), [x, y], now);
}

pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, now: f64) -> Lifted {
    finger_up(scene, only_pointer(), [x, y], now)
}

pub(crate) fn drag_begin(scene: &Scene, x: f32, y: f32, at: f64) -> bool {
    with(|host| {
        let hit = host.node_at(scene, x, y);
        let (drag, caught) = host.drag_from(scene, hit, [x, y], true, at);
        let mut finger = Finger::new(Pointer::Touch(0), [x, y]);
        (finger.hit, finger.drag) = (hit, drag);
        host.pointers.fingers = vec![finger];
        caught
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
        moved != Moved::Nothing
    })
}

pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| {
        let finger = host.pointers.fingers.pop();
        host.drag_end(finger.and_then(|finger| finger.drag), at).0
    })
}
