//! What a pointer does to what is under it: taps, presses and scrolls.

use aratu_scene::Scene;

use super::{Axis, Host, NodeRef, press, with};

/// How far a touch travels before it scrolls instead of tapping, in points.
const SLOP: f32 = 10.0;
/// How far back the speed of a release is measured, in seconds.
const TRAIL: f64 = 0.1;
/// The slowest release that leaves the content coasting, in points per second.
const FLING: f32 = 50.0;

/// The elements a pointer that is down will tap and shows pressed.
#[derive(Default)]
pub(super) struct Pointer {
    tap: Option<NodeRef>,
    press: Option<NodeRef>,
}

/// A touch that went down on a pane that can scroll.
pub(super) struct Drag {
    pub(super) pane: usize,
    start: [f32; 2],
    last: f32,
    pub(super) scrolling: bool,
    /// When and where the touch was lately, to tell its speed at release.
    trail: Vec<(f64, [f32; 2])>,
}

impl Host {
    /// A touch went down; `true` when it stopped content that was coasting.
    fn drag_begin(&mut self, x: f32, y: f32, at: f64) -> bool {
        self.drag = None;
        let Some(pane) = self.pane_at(x, y) else {
            return false;
        };
        let mut caught = false;
        let mut ancestor = pane;
        while ancestor != 0 {
            let current = &mut self.panes[ancestor];
            caught |= current.momentum.stop();
            caught |= current.elastic.as_ref().is_some_and(|e| e.offset() != 0.0);
            ancestor = current.parent;
        }
        let [across, down] = self.unturned(pane, [x, y]);
        self.drag = Some(Drag {
            pane,
            start: [x, y],
            last: self.panes[pane].axis.component(across, down),
            scrolling: false,
            trail: vec![(at, [x, y])],
        });
        caught
    }

    /// Lock to the dominant axis when the finger travels beyond the tap threshold.
    fn drag_move(&mut self, x: f32, y: f32, at: f64) -> bool {
        let Some(mut drag) = self.drag.take() else {
            return false;
        };
        if !drag.scrolling {
            let dx = x - drag.start[0];
            let dy = y - drag.start[1];
            if dx.abs().max(dy.abs()) < SLOP {
                self.drag = Some(drag);
                return false;
            }
            let from = self.unturned(drag.pane, drag.start);
            let to = self.unturned(drag.pane, [x, y]);
            let axis = Axis::dominant(to[0] - from[0], to[1] - from[1]);
            let Some(pane) = self.along(drag.pane, axis) else {
                return true;
            };
            drag.pane = pane;
            drag.scrolling = true;
            let [across, down] = self.unturned(pane, [x, y]);
            drag.last = axis.component(across, down);
        }
        let [across, down] = self.unturned(drag.pane, [x, y]);
        let current = self.panes[drag.pane].axis.component(across, down);
        self.drag_by(drag.pane, drag.last - current);
        drag.last = current;
        drag.trail.retain(|(then, _)| at - then <= TRAIL);
        drag.trail.push((at, [x, y]));
        self.drag = Some(drag);
        true
    }

    /// The touch lifted; `true` when it left the content coasting.
    fn drag_end(&mut self, at: f64) -> bool {
        let Some(drag) = self.drag.take().filter(|drag| drag.scrolling) else {
            return false;
        };
        let axis = self.panes[drag.pane].axis;
        let recent = drag.trail.iter().find(|(then, _)| at - then <= TRAIL);
        let speed = match (recent, drag.trail.last()) {
            (Some(&(then, from)), Some(&(now, to))) if now > then => {
                let (from, to) = (self.unturned(drag.pane, from), self.unturned(drag.pane, to));
                axis.component(from[0] - to[0], from[1] - to[1]) / (now - then) as f32
            }
            _ => 0.0,
        };
        let returning = self.release_edge(drag.pane, speed);
        let pane = &mut self.panes[drag.pane];
        let moving =
            returning || (speed.is_finite() && speed.abs() >= FLING && pane.momentum.start(speed));
        if moving {
            pane.released_at = Some(at);
        }
        moving
    }
}

pub(crate) fn drag_begin(x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_begin(x, y, at))
}

pub(crate) fn drag_move(x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_move(x, y, at))
}

pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| host.drag_end(at))
}

/// The element a tap at the point goes to: the innermost one under it with `on_tap`.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    let hit = scene.hit_test(x, y)?;
    with(|host| {
        let node = *host.by_quad.get(&(hit.layer, hit.quad))?;
        host.handling(node, &host.taps)
    })
}

/// The element a press at the point shows pressed: the innermost one under it with `on_press`.
pub(crate) fn pressable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    let hit = scene.hit_test(x, y)?;
    with(|host| {
        let node = *host.by_quad.get(&(hit.layer, hit.quad))?;
        host.handling(node, &host.presses)
    })
}

pub(crate) fn tap(target: NodeRef) {
    let handler = with(|host| {
        host.holds(target)
            .then(|| host.taps.remove(&target.node))
            .flatten()
    });
    let Some(mut handler) = handler else {
        return;
    };
    handler();
    with(|host| {
        if host.holds(target) {
            host.taps.insert(target.node, handler);
        }
    });
}

fn set_pressed(target: NodeRef, down: bool) {
    let handler = with(|host| {
        host.holds(target)
            .then(|| host.presses.remove(&target.node))
            .flatten()
    });
    let Some(mut handler) = handler else {
        return;
    };
    handler(down);
    with(|host| {
        if host.holds(target) {
            host.presses.insert(target.node, handler);
        }
    });
}

/// A touch or click went down: focuses a field under it, shows the element under it pressed
/// and keeps where its tap would go. A touch that stops coasting content does neither. `true`
/// when a field took it.
pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let field = press(scene, x, y);
    let mut pointer = Pointer {
        tap: tappable_at(scene, x, y),
        press: pressable_at(scene, x, y),
    };
    if touch && drag_begin(x, y, now) {
        pointer = Pointer::default();
    }
    let pressed = pointer.press;
    with(|host| host.pointer = pointer);
    if let Some(target) = pressed {
        set_pressed(target, true);
    }
    field
}

/// A touch moved; once it scrolls, it neither taps nor shows anything pressed.
pub(crate) fn pointer_move(x: f32, y: f32, touch: bool, now: f64) {
    if !(touch && drag_move(x, y, now)) {
        return;
    }
    let released = with(|host| {
        host.pointer.tap = None;
        host.pointer.press.take()
    });
    if let Some(target) = released {
        set_pressed(target, false);
    }
}

/// The pointer lifted: what it pressed is released, and it taps the element it went down on if
/// it lifts over it. `true` when a touch left content coasting.
pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let coasting = touch && drag_end(now);
    let Pointer { tap: target, press } = with(|host| std::mem::take(&mut host.pointer));
    if let Some(pressed) = press {
        set_pressed(pressed, false);
    }
    if let Some(target) = target
        && tappable_at(scene, x, y) == Some(target)
    {
        tap(target);
    }
    coasting
}
