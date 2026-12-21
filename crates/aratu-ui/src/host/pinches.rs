//! Two fingers that move, enlarge and turn an element.

use aratu_scene::Scene;
use aratu_shell::Pointer;

use super::gestures::{Finger, Follower, PanPhase, SLOP, TRAIL, Told};
use super::{Host, NodeRef};

/// The least apart two fingers are taken to be, in points: any closer, one point enlarges too much.
const CLOSE: f32 = 24.0;
/// How soon after one finger's move the other's is told, when both moved at once, in seconds.
const TOGETHER: f64 = 0.002;

/// How two fingers moved, enlarged and turned an element of `size`, `about` its middle, in points.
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

/// Two fingers over an element that takes them: where they were when they did, and where they are.
pub(super) struct Pinching {
    target: NodeRef,
    fingers: [Pointer; 2],
    from: [[f32; 2]; 2],
    at: [[f32; 2]; 2],
    turn: f32,
    began: Option<f64>,
    trail: Vec<(f64, [f32; 2])>,
}

fn middle([one, other]: [[f32; 2]; 2]) -> [f32; 2] {
    [0, 1].map(|axis| (one[axis] + other[axis]) / 2.0)
}

fn between([one, other]: [[f32; 2]; 2]) -> [f32; 2] {
    [0, 1].map(|axis| other[axis] - one[axis])
}

fn apart(points: [[f32; 2]; 2]) -> f32 {
    let [across, down] = between(points);
    across.hypot(down)
}

/// How far clockwise one way is from another, the short way round.
fn turned(from: [f32; 2], to: [f32; 2]) -> f32 {
    let across = from[0] * to[1] - from[1] * to[0];
    across.atan2(from[0] * to[0] + from[1] * to[1])
}

impl Pinching {
    /// Whether the fingers went apart, together or round, or somewhere both with nothing to follow.
    fn strays(&self) -> bool {
        let (from, at) = (apart(self.from), apart(self.at));
        let [across, down] = between([middle(self.from), middle(self.at)]);
        (at - from).abs() >= SLOP
            || (self.turn * at / 2.0).abs() >= SLOP
            || across.hypot(down) >= 1.5 * SLOP
    }
}

impl Host {
    pub(super) fn is_pinching(&self) -> bool {
        self.pinch
            .as_ref()
            .is_some_and(|pinch| pinch.began.is_some())
    }

    /// Gives the last two fingers the innermost element under both that takes them, if any.
    pub(super) fn meet(&mut self) {
        let touches = |finger: &&Finger| finger.pointer != Pointer::Mouse;
        let mut fingers = self.fingers.iter().rev().filter(touches);
        let (Some(last), Some(other), None) = (fingers.next(), fingers.next(), &self.pinch) else {
            return;
        };
        let takes = |node: &usize| {
            let mut under = self.ancestors(other.hit);
            self.pinches.contains_key(node)
                && under.any(|under| under == *node)
                && self.moves_within(other, *node)
        };
        let Some(target) = self.ancestors(last.hit).find(takes) else {
            return;
        };
        let at = [other.at, last.at];
        self.pinch = Some(Pinching {
            target: self.node_ref(target),
            fingers: [other.pointer, last.pointer],
            from: at,
            at,
            turn: 0.0,
            began: None,
            trail: Vec::new(),
        });
    }

    /// Whether what follows a finger, if anything does, is an element or in it.
    fn moves_within(&self, finger: &Finger, target: usize) -> bool {
        let moved = match finger.follower() {
            None => return true,
            Some(Follower::Pan(moved)) => Some(moved.node),
            Some(Follower::Pane(pane)) => {
                let mut under = self.ancestors(finger.hit);
                under.find(|node| self.pane_of[*node] == Some(pane))
            }
        };
        self.ancestors(moved).any(|node| node == target)
    }

    /// Goes on with a pinch, and begins it when it is meant; `None` if the finger is not in one yet.
    pub(super) fn pinch_moved(&mut self, finger: &mut Finger, now: f64) -> Option<Told> {
        let is_in = |pinch: &mut Pinching| pinch.fingers.contains(&finger.pointer);
        let mut pinch = self.pinch.take_if(is_in)?;
        let before = between(pinch.at);
        pinch.at[usize::from(pinch.fingers[1] == finger.pointer)] = finger.at;
        pinch.turn += turned(before, between(pinch.at));
        let mut told = Told::default();
        if pinch.began.is_none() {
            if !pinch.strays() {
                self.pinch = Some(pinch);
                return None;
            }
            pinch.began = Some(now);
            self.let_go_alone(finger, &mut told, now);
            let mut fingers = self.fingers.iter();
            let other = fingers.position(|other| pinch.fingers.contains(&other.pointer));
            if let Some(index) = other {
                let mut other = self.fingers.remove(index);
                self.let_go_alone(&mut other, &mut told, now);
                self.fingers.insert(index, other);
            }
        }
        if pinch.began.is_some_and(|began| now - began < TOGETHER) {
            (pinch.from, pinch.turn) = (pinch.at, 0.0);
        }
        (pinch.trail).retain(|(then, _)| (TOGETHER..=TRAIL).contains(&(now - then)));
        pinch.trail.push((now, middle(pinch.at)));
        told.pinched = self.pinched(&pinch, PanPhase::Moved, now);
        self.pinch = Some(pinch);
        Some(told)
    }

    /// A finger went off with something around the element that two of them could have taken.
    pub(super) fn pinch_lost(&mut self, finger: &Finger) {
        let went = |pinch: &Pinching| {
            let is_in = pinch.fingers.contains(&finger.pointer);
            is_in && !self.moves_within(finger, pinch.target.node)
        };
        if self.pinch.as_ref().is_some_and(went) {
            self.pinch = None;
        }
    }

    /// A finger lifted: `None` if it was in no pinch, or in one that never began.
    pub(super) fn pinch_ended(
        &mut self,
        scene: &Scene,
        pointer: Pointer,
        now: f64,
    ) -> Option<Told> {
        let is_in = |pinch: &mut Pinching| pinch.fingers.contains(&pointer);
        let pinch = self.pinch.take_if(is_in)?;
        pinch.began?;
        let [one, other] = pinch.fingers;
        self.go_on_alone(scene, if one == pointer { other } else { one }, now);
        let mut told = Told::default();
        told.pinched = self.pinched(&pinch, PanPhase::Released, now);
        Some(told)
    }

    pub(super) fn pinch_cancelled(&mut self) -> Option<(NodeRef, Pinch)> {
        let pinch = self.pinch.take().filter(|pinch| pinch.began.is_some())?;
        self.pinched(&pinch, PanPhase::Cancelled, 0.0)
    }

    /// What the fingers did with the element, in the coordinates it is moved in.
    fn pinched(&self, pinch: &Pinching, phase: PanPhase, now: f64) -> Option<(NodeRef, Pinch)> {
        let node = pinch.target.node;
        if !self.holds(pinch.target) {
            return None;
        }
        let space = self.space_of(node);
        let placed = |points: [[f32; 2]; 2]| points.map(|point| self.unturned(space, point));
        let (from, at) = (placed(pinch.from), placed(pinch.at));
        let (before, shift) = (middle(from), self.panes[space].shift);
        let frame = self.frames[node];
        let speed = match phase {
            PanPhase::Cancelled => [0.0, 0.0],
            _ => self.speed_along(space, &pinch.trail, now),
        };
        let pinched = Pinch {
            phase,
            about: [
                before[0] - shift[0] - frame.x - frame.w / 2.0,
                before[1] - shift[1] - frame.y - frame.h / 2.0,
            ],
            by: between([before, middle(at)]),
            scale: apart(at).max(CLOSE) / apart(from).max(CLOSE),
            turn: pinch.turn,
            speed,
            size: [frame.w, frame.h],
        };
        Some((pinch.target, pinched))
    }
}
