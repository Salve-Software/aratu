//! What a pointer does to what is under it: taps, presses, holds, pans and scrolls.

use std::collections::HashMap;

use aratu_scene::Scene;

use super::{Axis, Host, NodeRef, with};

/// How far a pointer travels before it drags instead of tapping, in points.
const SLOP: f32 = 10.0;
/// How far back the speed of a release is measured, in seconds.
const TRAIL: f64 = 0.1;
/// The slowest release that leaves the content coasting, in points per second.
const FLING: f32 = 50.0;
/// How long a pointer stays down and still before it is a long press, in seconds.
const HOLD: f64 = 0.5;
/// How soon, in seconds, a press comes after another at the same place to count with it.
const AGAIN: f64 = 0.4;

/// The way a pointer has to go for an element to follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanAxis {
    Horizontal,
    Vertical,
    Any,
}

impl PanAxis {
    fn takes(self, axis: Axis) -> bool {
        match self {
            Self::Horizontal => axis == Axis::Horizontal,
            Self::Vertical => axis == Axis::Vertical,
            Self::Any => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanPhase {
    Moved,
    Released,
    Cancelled,
}

/// How far a pointer took an element of `size`, in points, and how fast it let go, in points a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pan {
    pub phase: PanPhase,
    pub by: [f32; 2],
    pub speed: [f32; 2],
    pub size: [f32; 2],
}

pub(crate) type Tap = Box<dyn FnMut()>;
pub(crate) type Press = Box<dyn FnMut(bool)>;
pub(crate) type PanHandler = Box<dyn FnMut(Pan)>;

/// The elements a pointer that is down will tap and hold, a field among them, and the pressed one.
#[derive(Default)]
pub(super) struct Pointer {
    tap: Option<NodeRef>,
    press: Option<NodeRef>,
    hold: Option<(NodeRef, f64)>,
    text: Option<(NodeRef, f64)>,
    start: [f32; 2],
    touch: bool,
}

impl Pointer {
    fn strays(&self, x: f32, y: f32) -> bool {
        let [from_x, from_y] = self.start;
        (x - from_x).abs().max((y - from_y).abs()) >= SLOP
    }
}

/// The last press: when it was, where, and how many there were at once before and with it.
#[derive(Clone, Copy, Default)]
pub(super) struct Presses {
    at: f64,
    place: [f32; 2],
    count: u32,
}

/// What a pointer left when it lifted: content that coasts, and a field that takes text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lifted {
    pub(crate) coasting: bool,
    pub(crate) field: bool,
}

/// What follows a pointer that dragged past the slop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Follower {
    Pane(usize),
    Pan(NodeRef),
}

/// A pointer that went down where something can follow it, and where it has been lately.
pub(super) struct Drag {
    hit: Option<usize>,
    pane: Option<usize>,
    origin: [f32; 2],
    last: [f32; 2],
    follower: Option<Follower>,
    trail: Vec<(f64, [f32; 2])>,
}

impl Drag {
    /// The pane the pointer scrolls now.
    pub(super) fn scrolls(&self) -> Option<usize> {
        match self.follower {
            Some(Follower::Pane(pane)) => Some(pane),
            _ => None,
        }
    }

    /// Whether the pointer takes something along.
    pub(super) fn moves(&self) -> bool {
        self.follower.is_some()
    }

    /// Whether the drag began over a pane or scrolls it.
    pub(super) fn is_over(&self, pane: usize) -> bool {
        self.pane == Some(pane) || self.scrolls() == Some(pane)
    }
}

/// What a move of the pointer did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moved {
    Nothing,
    Dragged,
    Panned(NodeRef, Pan),
}

impl Host {
    /// Gives a field what a press at a point means to it, or takes the focus away; `true` for one.
    fn press_text(&mut self, scene: &Scene, [x, y]: [f32; 2], now: f64) -> bool {
        let last = self.presses_in_row;
        let near = Pointer {
            start: last.place,
            ..Pointer::default()
        };
        let again = last.count > 0 && now - last.at <= AGAIN && !near.strays(x, y);
        self.presses_in_row = Presses {
            at: now,
            place: [x, y],
            count: if again { last.count + 1 } else { 1 },
        };
        if self.press_field(scene, x, y, self.presses_in_row.count) {
            return true;
        }
        let tapped = self.node_at(scene, x, y);
        if tapped.is_none_or(|node| self.handling(node, &self.taps).is_none()) {
            self.leave_field();
        }
        false
    }

    pub(super) fn ancestors(&self, node: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(node, |node| self.parents[*node])
    }

    fn node_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y)?;
        self.by_quad.get(&(hit.layer, hit.quad)).copied()
    }

    /// Stops what is coasting in a pane and in the ones it is in; `true` when something was.
    fn catch(&mut self, mut pane: usize) -> bool {
        let mut caught = false;
        while pane != 0 {
            let current = &mut self.panes[pane];
            caught |= current.momentum.stop();
            caught |= current.elastic.as_ref().is_some_and(|e| e.offset() != 0.0);
            pane = current.parent;
        }
        caught
    }

    /// Gets ready to follow a pointer that went down; `true` when it stopped coasting content.
    fn drag_begin(&mut self, scene: &Scene, at: [f32; 2], touch: bool, now: f64) -> bool {
        let hit = self.node_at(scene, at[0], at[1]);
        let pane = match touch {
            true => self.pane_at(scene, at[0], at[1]),
            false => None,
        };
        let pans = self
            .ancestors(hit)
            .any(|node| self.pans.contains_key(&node));
        self.drag = (pane.is_some() || pans).then(|| Drag {
            hit,
            pane,
            origin: at,
            last: at,
            follower: None,
            trail: vec![(now, at)],
        });
        pane.is_some_and(|pane| self.catch(pane))
    }

    /// Whether a pane has somewhere to go when the pointer moves it by `travel`.
    fn gives(&self, pane: usize, travel: f32) -> bool {
        let pane = &self.panes[pane];
        match travel > 0.0 {
            true => pane.scrolled > 0.0,
            false => pane.scrolled < pane.extent,
        }
    }

    /// The innermost that goes the pointer's way; a pane at its end gives way to a pan outside.
    fn follower(&self, drag: &Drag, to: [f32; 2]) -> Option<Follower> {
        let space = drag.pane.unwrap_or(0);
        let (from, to) = (self.unturned(space, drag.origin), self.unturned(space, to));
        let travel = [to[0] - from[0], to[1] - from[1]];
        let axis = Axis::dominant(travel[0], travel[1]);
        let mut at_its_end = None;
        for node in self.ancestors(drag.hit) {
            if self.pans.get(&node).is_some_and(|(way, _)| way.takes(axis)) {
                return Some(Follower::Pan(self.node_ref(node)));
            }
            let Some(pane) = self.pane_of[node].filter(|_| drag.pane.is_some()) else {
                continue;
            };
            let scrolls = &self.panes[pane];
            if scrolls.axis == axis && scrolls.extent > 0.0 {
                if self.gives(pane, axis.component(travel[0], travel[1])) {
                    return Some(Follower::Pane(at_its_end.unwrap_or(pane)));
                }
                at_its_end = at_its_end.or(Some(pane));
            }
        }
        at_its_end
            .or_else(|| self.along(drag.pane?, axis))
            .map(Follower::Pane)
    }

    /// The pane whose coordinates an element is moved in.
    fn space_of(&self, node: usize) -> usize {
        let Some((layer, _)) = self.quads[node] else {
            return 0;
        };
        let pane = self.pane_of_layer.get(&layer).copied().unwrap_or(0);
        match self.moved_of[node] == Some(pane) {
            true => self.panes[pane].parent,
            false => pane,
        }
    }

    /// Where the pointer has taken an element since it began to follow it.
    fn pan(&self, phase: PanPhase, target: NodeRef, drag: &Drag, now: f64) -> Pan {
        let space = self.space_of(target.node);
        let from = self.unturned(space, drag.origin);
        let to = self.unturned(space, drag.last);
        let frame = self.frames[target.node];
        Pan {
            phase,
            by: [to[0] - from[0], to[1] - from[1]],
            speed: match phase {
                PanPhase::Cancelled => [0.0, 0.0],
                _ => self.speed(space, drag, now),
            },
            size: [frame.w, frame.h],
        }
    }

    fn drag_move(&mut self, x: f32, y: f32, at: f64) -> Moved {
        let Some(mut drag) = self.drag.take() else {
            return Moved::Nothing;
        };
        if drag.follower.is_none() {
            let [dx, dy] = [x - drag.origin[0], y - drag.origin[1]];
            if dx.abs().max(dy.abs()) < SLOP {
                self.drag = Some(drag);
                return Moved::Nothing;
            }
            drag.follower = self.follower(&drag, [x, y]);
            if drag.follower.is_none() {
                return match drag.pane {
                    Some(_) => Moved::Dragged,
                    None => Moved::Nothing,
                };
            }
            (drag.origin, drag.last) = ([x, y], [x, y]);
        }
        let before = std::mem::replace(&mut drag.last, [x, y]);
        drag.trail.retain(|(then, _)| at - then <= TRAIL);
        drag.trail.push((at, [x, y]));
        let moved = match drag.follower {
            Some(Follower::Pane(pane)) => {
                let (from, to) = (self.unturned(pane, before), self.unturned(pane, [x, y]));
                let axis = self.panes[pane].axis;
                self.drag_by(pane, axis.component(from[0] - to[0], from[1] - to[1]));
                Moved::Dragged
            }
            Some(Follower::Pan(target)) if self.holds(target) => {
                Moved::Panned(target, self.pan(PanPhase::Moved, target, &drag, at))
            }
            _ => return Moved::Dragged,
        };
        self.drag = Some(drag);
        moved
    }

    /// How fast the pointer was going in a pane's coordinates, over the last tenth of a second.
    fn speed(&self, space: usize, drag: &Drag, now: f64) -> [f32; 2] {
        let recent = drag.trail.iter().find(|(then, _)| now - then <= TRAIL);
        let (Some(&(then, from)), Some(&(last, to))) = (recent, drag.trail.last()) else {
            return [0.0, 0.0];
        };
        if last <= then {
            return [0.0, 0.0];
        }
        let (from, to) = (self.unturned(space, from), self.unturned(space, to));
        let seconds = (last - then) as f32;
        [(to[0] - from[0]) / seconds, (to[1] - from[1]) / seconds]
    }

    /// The pointer lifted; `true` when it left content coasting, and what it was panning.
    fn drag_end(&mut self, now: f64) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = self.drag.take() else {
            return (false, None);
        };
        match drag.follower {
            None => (false, None),
            Some(Follower::Pan(target)) if self.holds(target) => {
                let released = self.pan(PanPhase::Released, target, &drag, now);
                (false, Some((target, released)))
            }
            Some(Follower::Pan(_)) => (false, None),
            Some(Follower::Pane(pane)) => {
                let [across, down] = self.speed(pane, &drag, now);
                let speed = -self.panes[pane].axis.component(across, down);
                let returning = self.release_edge(pane, speed);
                let current = &mut self.panes[pane];
                let flung = speed.is_finite() && speed.abs() >= FLING;
                let moving = returning || (flung && current.momentum.start(speed));
                if moving {
                    current.released_at = Some(now);
                }
                (moving, None)
            }
        }
    }

    /// The pointer was taken away: as `drag_end`, with no speed.
    fn drag_cancel(&mut self) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = self.drag.take() else {
            return (false, None);
        };
        match drag.follower {
            Some(Follower::Pan(target)) if self.holds(target) => {
                let cancelled = self.pan(PanPhase::Cancelled, target, &drag, 0.0);
                (false, Some((target, cancelled)))
            }
            Some(Follower::Pane(pane)) => (self.release_edge(pane, 0.0), None),
            _ => (false, None),
        }
    }
}

/// Runs an element's handler outside the host, which it may come back into.
fn call<H>(
    target: NodeRef,
    handlers: fn(&mut Host) -> &mut HashMap<usize, H>,
    run: impl FnOnce(&mut H),
) {
    let handler = with(|host| match host.holds(target) {
        true => handlers(host).remove(&target.node),
        false => None,
    });
    let Some(mut handler) = handler else { return };
    run(&mut handler);
    with(|host| {
        if host.holds(target) {
            handlers(host).insert(target.node, handler);
        }
    });
}

pub(crate) fn tap(target: NodeRef) {
    call(target, |host| &mut host.taps, |tap| tap());
}

fn set_pressed(target: Option<NodeRef>, down: bool) {
    if let Some(target) = target {
        call(target, |host| &mut host.presses, |press| press(down));
    }
}

fn pan(target: NodeRef, event: Pan) {
    call(target, |host| &mut host.pans, |(_, pan)| pan(event));
}

/// The element a tap at the point goes to: the innermost one under it with `on_tap`.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    with(|host| host.handling(host.node_at(scene, x, y)?, &host.taps))
}

/// Shows what it presses, unless it stopped a coast; a mouse focuses a field, `true` for one.
pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    if touch && with(|host| host.grab_handle([x, y])) {
        with(|host| (host.pointer, host.drag) = (Pointer::default(), None));
        return false;
    }
    let field = with(|host| {
        if !touch {
            host.put_handles_away();
        }
        let field = !touch && host.press_text(scene, [x, y], now);
        let once = field && host.presses_in_row.count == 1;
        host.selecting = host.focused.filter(|_| once);
        field
    });
    let pressed = with(|host| {
        let hit = host.node_at(scene, x, y);
        let caught = host.drag_begin(scene, [x, y], touch, now);
        host.pointer = match hit.filter(|_| !caught) {
            None => Pointer {
                start: [x, y],
                touch: touch && !caught,
                ..Pointer::default()
            },
            Some(node) => {
                let held = host.handling(node, &host.holds);
                let text = host.field_at(scene, x, y);
                Pointer {
                    tap: host.handling(node, &host.taps),
                    press: host.handling(node, &host.presses),
                    hold: held.map(|target| (target, now + HOLD)),
                    text: text
                        .filter(|_| touch && held.is_none())
                        .map(|field| (host.node_ref(field), now + HOLD)),
                    start: [x, y],
                    touch,
                }
            }
        };
        host.pointer.press
    });
    set_pressed(pressed, true);
    field
}

/// The pointer moved; once something follows it, it neither taps nor shows anything pressed.
pub(crate) fn pointer_move(x: f32, y: f32, now: f64) {
    let (moved, released) = with(|host| {
        if let Some(node) = host.selecting {
            host.select_to(node, x, y);
            return (Moved::Nothing, None);
        }
        if host.handles.is_held() {
            host.pull_handle([x, y]);
            return (Moved::Nothing, None);
        }
        let moved = host.drag_move(x, y, now);
        if host.pointer.strays(x, y) {
            (host.pointer.hold, host.pointer.text) = (None, None);
        }
        match moved {
            Moved::Nothing => (moved, None),
            _ => (moved, std::mem::take(&mut host.pointer).press),
        }
    });
    set_pressed(released, false);
    if let Moved::Panned(target, moved) = moved {
        pan(target, moved);
    }
}

/// Lets go of what was pressed or panned, and taps; a finger that did not drag focuses a field.
pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, now: f64) -> Lifted {
    if let Some(from_hold) = with(Host::let_go_of_handle) {
        return Lifted {
            coasting: false,
            field: from_hold,
        };
    }
    let (coasting, panned, pointer, field) = with(|host| {
        host.selecting = None;
        let (coasting, panned) = host.drag_end(now);
        let pointer = std::mem::take(&mut host.pointer);
        let tapped = pointer.touch && !pointer.strays(x, y);
        let before = host.selection_now();
        let field = tapped && host.press_text(scene, [x, y], now);
        if field {
            host.finger_left_text(before);
        }
        (coasting, panned, pointer, field)
    });
    set_pressed(pointer.press, false);
    if let Some((target, released)) = panned {
        pan(target, released);
    }
    if let Some(target) = pointer.tap
        && tappable_at(scene, x, y) == Some(target)
    {
        tap(target);
    }
    Lifted { coasting, field }
}

/// The system took the pointer away: nothing is tapped or thrown. `true` when content springs back.
pub(crate) fn pointer_cancel() -> bool {
    let ((returning, panned), pointer) = with(|host| {
        host.selecting = None;
        host.let_go_of_handle();
        (host.drag_cancel(), std::mem::take(&mut host.pointer))
    });
    set_pressed(pointer.press, false);
    if let Some((target, cancelled)) = panned {
        pan(target, cancelled);
    }
    returning
}

/// When the pointer that is down becomes a long press.
pub(crate) fn hold_due() -> Option<f64> {
    with(|host| {
        let element = host.pointer.hold.map(|(_, due)| due);
        element.or(host.pointer.text.map(|(_, due)| due))
    })
}

/// Tells what is under the pointer that it has been held long enough, and no tap follows; `true` then.
pub(crate) fn hold(now: f64) -> bool {
    let is_due = |due: f64| now >= due;
    let held = with(|host| {
        let element = host.pointer.hold.filter(|(_, due)| is_due(*due));
        let text = host.pointer.text.filter(|(_, due)| is_due(*due));
        if element.is_none() && text.is_none() {
            return None;
        }
        let pointer = std::mem::take(&mut host.pointer);
        if let Some((field, _)) = text.filter(|(field, _)| host.holds(*field)) {
            host.drag = None;
            host.hold_text(field.node, pointer.start);
        }
        Some((element.map(|(target, _)| target), pointer.press))
    });
    let Some((target, pressed)) = held else {
        return false;
    };
    set_pressed(pressed, false);
    if let Some(target) = target {
        call(target, |host| &mut host.holds, |hold| hold());
    }
    true
}

#[cfg(test)]
pub(crate) fn drag_begin(scene: &Scene, x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_begin(scene, [x, y], true, at))
}

#[cfg(test)]
pub(crate) fn drag_move(x: f32, y: f32, at: f64) -> bool {
    with(|host| host.drag_move(x, y, at)) != Moved::Nothing
}

#[cfg(test)]
pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| host.drag_end(at)).0
}
