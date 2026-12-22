//! Two fingers that move, enlarge and turn an element.

use aratu_scene::{Scene, Transform};
use aratu_shell::Pointer;

use super::gestures::Finger;
use super::gestures::drags::{Follower, SLOP, TRAIL};
use super::gestures::listeners::{Told, tell};
use super::gestures::pans::PanPhase;
use super::nodes::NodeRef;
use super::{Host, with};

/// The least apart two fingers are taken to be, in points: any closer, one point enlarges too much.
const CLOSE: f32 = 24.0;
/// How soon after one finger's move the other's is told, when both moved at once, in seconds.
const TOGETHER: f64 = 0.002;
/// How far apart the two fingers of a trackpad are taken to be as they begin, in points.
const SPREAD: f32 = 100.0;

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

/// Two fingers over an element that takes them, or a trackpad's: where they were, and where they are.
pub(super) struct Pinching {
    target: NodeRef,
    fingers: Option<[Pointer; 2]>,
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
    fn has(&self, pointer: Pointer) -> bool {
        let mut fingers = self.fingers.iter().flatten();
        fingers.any(|finger| *finger == pointer)
    }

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
        self.pointers
            .pinch
            .as_ref()
            .is_some_and(|pinch| pinch.began.is_some())
    }

    /// Gives the last two fingers the innermost element under both that takes them, if any.
    pub(super) fn meet(&mut self) {
        let touches = |finger: &&Finger| finger.pointer != Pointer::Mouse;
        let mut fingers = self.pointers.fingers.iter().rev().filter(touches);
        let (Some(last), Some(other), None) =
            (fingers.next(), fingers.next(), &self.pointers.pinch)
        else {
            return;
        };
        let takes = |node: &usize| {
            let mut under = self.ancestors(other.hit);
            self.listeners.pinches.contains_key(node)
                && under.any(|under| under == *node)
                && self.moves_within(other, *node)
        };
        let Some(target) = self.ancestors(last.hit).find(takes) else {
            return;
        };
        let at = [other.at, last.at];
        self.pointers.pinch = Some(Pinching {
            target: self.node_ref(target),
            fingers: Some([other.pointer, last.pointer]),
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
                under.find(|node| self.panes.of_node[*node] == Some(pane))
            }
        };
        self.ancestors(moved).any(|node| node == target)
    }

    /// Goes on with a pinch, and begins it when it is meant; `None` if the finger is not in one yet.
    pub(super) fn pinch_moved(&mut self, finger: &mut Finger, now: f64) -> Option<Told> {
        let mut pinch = self
            .pointers
            .pinch
            .take_if(|pinch| pinch.has(finger.pointer))?;
        let before = between(pinch.at);
        let second = pinch.fingers.is_some_and(|[_, it]| it == finger.pointer);
        pinch.at[usize::from(second)] = finger.at;
        pinch.turn += turned(before, between(pinch.at));
        let mut told = Told::default();
        if pinch.began.is_none() {
            if !pinch.strays() {
                self.pointers.pinch = Some(pinch);
                return None;
            }
            pinch.began = Some(now);
            self.let_go_alone(finger, &mut told, now);
            let mut fingers = self.pointers.fingers.iter();
            let other = fingers.position(|other| pinch.has(other.pointer));
            if let Some(index) = other {
                let mut other = self.pointers.fingers.remove(index);
                self.let_go_alone(&mut other, &mut told, now);
                self.pointers.fingers.insert(index, other);
            }
        }
        if pinch.began.is_some_and(|began| now - began < TOGETHER) {
            (pinch.from, pinch.turn) = (pinch.at, 0.0);
        }
        (pinch.trail).retain(|(then, _)| (TOGETHER..=TRAIL).contains(&(now - then)));
        pinch.trail.push((now, middle(pinch.at)));
        told.pinched = self.pinched(&pinch, PanPhase::Moved, now);
        self.pointers.pinch = Some(pinch);
        Some(told)
    }

    /// A finger went off with something around the element that two of them could have taken.
    pub(super) fn pinch_lost(&mut self, finger: &Finger) {
        let went = |pinch: &Pinching| {
            pinch.has(finger.pointer) && !self.moves_within(finger, pinch.target.node)
        };
        if self.pointers.pinch.as_ref().is_some_and(went) {
            self.pointers.pinch = None;
        }
    }

    /// A finger lifted: `None` if it was in no pinch, or in one that never began.
    pub(super) fn pinch_ended(
        &mut self,
        scene: &Scene,
        pointer: Pointer,
        now: f64,
    ) -> Option<Told> {
        let pinch = self.pointers.pinch.take_if(|pinch| pinch.has(pointer))?;
        pinch.began?;
        let mut fingers = pinch.fingers.into_iter().flatten();
        if let Some(left) = fingers.find(|finger| *finger != pointer) {
            self.go_on_alone(scene, left, now);
        }
        let pinched = self.pinched(&pinch, PanPhase::Released, now);
        Some(Told::of_pinch(pinched))
    }

    /// Goes on with what a trackpad enlarges and turns: the innermost under a point that takes it.
    fn spread(&mut self, scene: &Scene, at: [f32; 2], by: f32, turn: f32, now: f64) -> Told {
        if self.pointers.pinch.is_none() {
            let hit = self.node_at(scene, at[0], at[1]);
            let takes = |node: &usize| self.listeners.pinches.contains_key(node);
            let target = self.ancestors(hit).find(takes);
            let aside = [-SPREAD / 2.0, SPREAD / 2.0].map(|aside| [at[0] + aside, at[1]]);
            self.pointers.pinch = target.map(|target| Pinching {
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
            return Told::default();
        };
        let spread = Transform::around(middle(pinch.at), by, turn);
        pinch.at = pinch.at.map(|point| spread.apply(point));
        pinch.turn += turn;
        let pinched = self.pinched(&pinch, PanPhase::Moved, now);
        self.pointers.pinch = Some(pinch);
        Told::of_pinch(pinched)
    }

    /// The trackpad's fingers lifted.
    fn spread_ended(&mut self, now: f64) -> Told {
        let pinch = self.pointers.pinch.take_if(|pinch| pinch.fingers.is_none());
        Told::of_pinch(pinch.and_then(|pinch| self.pinched(&pinch, PanPhase::Released, now)))
    }

    pub(super) fn pinch_cancelled(&mut self) -> Option<(NodeRef, Pinch)> {
        let pinch = self
            .pointers
            .pinch
            .take()
            .filter(|pinch| pinch.began.is_some())?;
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
        let frame = self.nodes.frames[node];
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

/// A trackpad enlarged and turned what is under a point, by so many times and so far clockwise.
pub(crate) fn spread(scene: &Scene, at: [f32; 2], by: f32, turn: f32, now: f64) {
    tell(with(|host| host.spread(scene, at, by, turn, now)));
}

pub(crate) fn spread_ended(now: f64) {
    tell(with(|host| host.spread_ended(now)));
}
