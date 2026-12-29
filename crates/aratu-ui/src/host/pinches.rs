use aratu_scene::{Scene, Transform};
use aratu_shell::Pointer;

use super::gestures::Finger;
use super::gestures::drags::{DragTarget, SLOP, VELOCITY_WINDOW};
use super::gestures::handlers::{GestureEvents, dispatch};
use super::gestures::pans::PanPhase;
use super::nodes::NodeRef;
use super::{Host, with};

const MIN_FINGER_DISTANCE: f32 = 24.0;
// In seconds. Fingers that move together are reported one after the other.
const EVENT_PAIR_SECONDS: f64 = 0.002;
const TRACKPAD_FINGER_DISTANCE: f32 = 100.0;

/// A pinch. `about` is relative to the center of the element, in points; `scale`, `turn` and `by`
/// are measured from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinch {
    pub phase: PanPhase,
    pub about: [f32; 2],
    pub by: [f32; 2],
    pub scale: f32,
    pub turn: f32,
    pub speed: [f32; 2],
    pub size: [f32; 2],
}

pub(crate) type PinchHandler = Box<dyn FnMut(Pinch)>;

pub(super) struct ActivePinch {
    target: NodeRef,
    fingers: Option<[Pointer; 2]>,
    from: [[f32; 2]; 2],
    at: [[f32; 2]; 2],
    turn: f32,
    began: Option<f64>,
    trail: Vec<(f64, [f32; 2])>,
}

fn midpoint([one, other]: [[f32; 2]; 2]) -> [f32; 2] {
    [0, 1].map(|axis| f32::midpoint(one[axis], other[axis]))
}

fn vector([one, other]: [[f32; 2]; 2]) -> [f32; 2] {
    [0, 1].map(|axis| other[axis] - one[axis])
}

fn distance(points: [[f32; 2]; 2]) -> f32 {
    let [across, down] = vector(points);
    across.hypot(down)
}

fn angle_between(from: [f32; 2], to: [f32; 2]) -> f32 {
    let across = from[0] * to[1] - from[1] * to[0];
    across.atan2(from[0] * to[0] + from[1] * to[1])
}

impl ActivePinch {
    fn has(&self, pointer: Pointer) -> bool {
        let mut fingers = self.fingers.iter().flatten();
        fingers.any(|finger| *finger == pointer)
    }

    fn is_past_slop(&self) -> bool {
        let (from, at) = (distance(self.from), distance(self.at));
        let [across, down] = vector([midpoint(self.from), midpoint(self.at)]);
        (at - from).abs() >= SLOP
            || (self.turn * at / 2.0).abs() >= SLOP
            || across.hypot(down) >= 1.5 * SLOP
    }
}

impl Host {
    pub(super) fn is_pinching(&self) -> bool {
        self.pointers
            .pinch
            .as_ref()
            .is_some_and(|pinch| pinch.began.is_some())
    }

    pub(super) fn pinches_with(&self, pointer: Pointer) -> bool {
        let pinch = self.pointers.pinch.as_ref();
        pinch.is_some_and(|pinch| pinch.began.is_some() && pinch.has(pointer))
    }

    pub(super) fn start_pinch(&mut self) {
        let fingers = self.pointers.fingers.iter().rev();
        let mut fingers =
            fingers.filter(|finger| finger.pointer != Pointer::Mouse && finger.is_free());
        let (Some(last), Some(other), None) =
            (fingers.next(), fingers.next(), &self.pointers.pinch)
        else {
            return;
        };
        let takes = |node: &usize| {
            self.handlers.pinches.contains_key(node)
                && !self.takes_no_fingers(*node)
                && other.hit.is_some_and(|hit| self.is_within(hit, *node))
                && self.is_dragging_inside(other, *node)
        };
        let Some(target) = self.ancestors(last.hit).find(takes) else {
            return;
        };
        let at = [other.at, last.at];
        self.pointers.pinch = Some(ActivePinch {
            target: self.node_ref(target),
            fingers: Some([other.pointer, last.pointer]),
            from: at,
            at,
            turn: 0.0,
            began: None,
            trail: Vec::new(),
        });
    }

    fn is_dragging_inside(&self, finger: &Finger, target: usize) -> bool {
        let moved = match finger.decided_target() {
            None => return true,
            Some(DragTarget::Pan(moved)) => Some(moved.element.node),
            Some(DragTarget::Pane(pane)) => {
                let mut under = self.ancestors(finger.hit);
                under.find(|node| self.panes.of_node.get(*node) == Some(pane))
            }
        };
        moved.is_some_and(|moved| self.is_within(moved, target))
    }

    pub(super) fn pinch_moved(&mut self, finger: &mut Finger, now: f64) -> Option<GestureEvents> {
        let mut pinch = self
            .pointers
            .pinch
            .take_if(|pinch| pinch.has(finger.pointer))?;
        let before = vector(pinch.at);
        let second = pinch.fingers.is_some_and(|[_, it]| it == finger.pointer);
        pinch.at[usize::from(second)] = finger.at;
        pinch.turn += angle_between(before, vector(pinch.at));
        let mut events = GestureEvents::default();
        if pinch.began.is_none() {
            if !pinch.is_past_slop() {
                self.pointers.pinch = Some(pinch);
                return None;
            }
            pinch.began = Some(now);
            self.cancel_single_gestures(finger, &mut events, now);
            let mut fingers = self.pointers.fingers.iter();
            let other = fingers.position(|other| pinch.has(other.pointer));
            if let Some(index) = other {
                let mut other = self.pointers.fingers.remove(index);
                self.cancel_single_gestures(&mut other, &mut events, now);
                self.pointers.fingers.insert(index, other);
            }
        }
        if pinch
            .began
            .is_some_and(|began| now - began < EVENT_PAIR_SECONDS)
        {
            (pinch.from, pinch.turn) = (pinch.at, 0.0);
        }
        (pinch.trail)
            .retain(|(then, _)| (EVENT_PAIR_SECONDS..=VELOCITY_WINDOW).contains(&(now - then)));
        pinch.trail.push((now, midpoint(pinch.at)));
        events.pinched = self.pinched(&pinch, PanPhase::Moved, now);
        self.pointers.pinch = Some(pinch);
        Some(events)
    }

    pub(super) fn cancel_pinch(&mut self, finger: &Finger) {
        let went = |pinch: &ActivePinch| {
            pinch.has(finger.pointer) && !self.is_dragging_inside(finger, pinch.target.node)
        };
        if self.pointers.pinch.as_ref().is_some_and(went) {
            self.pointers.pinch = None;
        }
    }

    pub(super) fn pinch_ended(&mut self, pointer: Pointer, now: f64) -> Option<GestureEvents> {
        let pinch = self.pointers.pinch.take_if(|pinch| pinch.has(pointer))?;
        pinch.began?;
        let mut fingers = pinch.fingers.into_iter().flatten();
        if let Some(left) = fingers.find(|finger| *finger != pointer) {
            self.resume_single_gesture(left, now);
        }
        let pinched = self.pinched(&pinch, PanPhase::Released, now);
        Some(GestureEvents::of_pinch(pinched))
    }

    fn spread(
        &mut self,
        scene: &Scene,
        at: [f32; 2],
        by: f32,
        turn: f32,
        now: f64,
    ) -> GestureEvents {
        if self.pointers.pinch.is_none() {
            let hit = self.node_at(scene, at[0], at[1]);
            let takes = |node: &usize| self.handlers.pinches.contains_key(node);
            let target = self.ancestors(hit).find(takes);
            let aside = [
                -TRACKPAD_FINGER_DISTANCE / 2.0,
                TRACKPAD_FINGER_DISTANCE / 2.0,
            ]
            .map(|aside| [at[0] + aside, at[1]]);
            self.pointers.pinch = target.map(|target| ActivePinch {
                target: self.node_ref(target),
                fingers: None,
                from: aside,
                at: aside,
                turn: 0.0,
                began: Some(now),
                trail: Vec::new(),
            });
        }
        let pinch = self.pointers.pinch.take_if(|pinch| pinch.fingers.is_none());
        let Some(mut pinch) = pinch else {
            return GestureEvents::default();
        };
        let spread = Transform::around(midpoint(pinch.at), by, turn);
        pinch.at = pinch.at.map(|point| spread.apply(point));
        pinch.turn += turn;
        let pinched = self.pinched(&pinch, PanPhase::Moved, now);
        self.pointers.pinch = Some(pinch);
        GestureEvents::of_pinch(pinched)
    }

    fn spread_ended(&mut self, now: f64) -> GestureEvents {
        let pinch = self.pointers.pinch.take_if(|pinch| pinch.fingers.is_none());
        GestureEvents::of_pinch(
            pinch.and_then(|pinch| self.pinched(&pinch, PanPhase::Released, now)),
        )
    }

    pub(super) fn pinch_cancelled(&mut self) -> Option<(NodeRef, Pinch)> {
        let pinch = self
            .pointers
            .pinch
            .take()
            .filter(|pinch| pinch.began.is_some())?;
        self.pinched(&pinch, PanPhase::Cancelled, 0.0)
    }

    fn pinched(&self, pinch: &ActivePinch, phase: PanPhase, now: f64) -> Option<(NodeRef, Pinch)> {
        let node = pinch.target.node;
        if !self.is_alive(pinch.target) {
            return None;
        }
        let space = self.containing_pane(node);
        let placed = |points: [[f32; 2]; 2]| points.map(|point| self.to_pane(space, point));
        let (from, at) = (placed(pinch.from), placed(pinch.at));
        let (before, shift) = (midpoint(from), self.panes[space].place.offset);
        let frame = self.nodes.frames[node];
        let speed = match phase {
            PanPhase::Cancelled => [0.0, 0.0],
            _ => self.velocity_in(space, &pinch.trail, now),
        };
        let about = [
            before[0] - shift[0] - frame.x - frame.w / 2.0,
            before[1] - shift[1] - frame.y - frame.h / 2.0,
        ];
        let is_mirrored = self.is_mirrored(node);
        let pinched = Pinch {
            phase,
            about: self.turned_in(node, about),
            by: self.turned_in(node, vector([before, midpoint(at)])),
            scale: distance(at).max(MIN_FINGER_DISTANCE) / distance(from).max(MIN_FINGER_DISTANCE),
            turn: if is_mirrored { -pinch.turn } else { pinch.turn },
            speed: self.turned_in(node, speed),
            size: [frame.w, frame.h],
        };
        Some((pinch.target, pinched))
    }
}

pub(crate) fn spread(scene: &Scene, at: [f32; 2], by: f32, turn: f32, now: f64) {
    dispatch(with(|host| host.spread(scene, at, by, turn, now)));
}

pub(crate) fn spread_ended(now: f64) {
    dispatch(with(|host| host.spread_ended(now)));
}
