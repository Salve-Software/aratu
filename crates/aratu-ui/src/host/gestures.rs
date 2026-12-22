//! What a pointer does to what is under it: taps, presses, holds, pans and scrolls.

use aratu_scene::Scene;
use aratu_shell::Pointer;
use rustc_hash::FxHashMap;

use super::links::{Link, LinkRef, tap_link};
use super::nodes::NodeRef;
use super::pinches::{Pinch, PinchHandler, Pinching};
use super::{Host, with};
use crate::element::Axis;

/// How far a pointer travels before it drags instead of tapping, in points.
pub(super) const SLOP: f32 = 10.0;
/// How far back the speed of a release is measured, in seconds.
pub(super) const TRAIL: f64 = 0.1;
/// The slowest release that leaves the content coasting, in points per second.
const FLING: f32 = 50.0;
/// The slowest release that takes a paged element on to the next box, in points per second.
const PAGE_THROW: f32 = 300.0;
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

/// Where two taps in a row were from the middle of an element of `size`, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tapped {
    pub about: [f32; 2],
    pub size: [f32; 2],
}

pub(crate) type Tap = Box<dyn FnMut()>;
pub(crate) type DoubleTap = Box<dyn FnMut(Tapped)>;
pub(crate) type Step = Box<dyn FnMut(bool)>;
pub(crate) type Press = Box<dyn FnMut(bool)>;
pub(crate) type PanHandler = Box<dyn FnMut(Pan)>;

/// The way an element is panned, whether it is for a pointer that went so far, and what hears it.
pub(crate) struct PanSpec {
    pub(crate) axis: PanAxis,
    pub(crate) when: Box<dyn Fn([f32; 2]) -> bool>,
    pub(crate) handler: PanHandler,
}

impl PanSpec {
    fn takes(&self, axis: Axis, travel: [f32; 2]) -> bool {
        self.axis.takes(axis) && (self.when)(travel)
    }
}

/// The elements a pointer that is down will tap and hold, a field among them, and the pressed one.
#[derive(Default)]
struct Aim {
    tap: Option<NodeRef>,
    twice: Option<NodeRef>,
    press: Option<NodeRef>,
    hold: Option<(NodeRef, f64)>,
    text: Option<(NodeRef, f64)>,
    link: Option<LinkRef>,
    start: [f32; 2],
    touch: bool,
}

impl Aim {
    fn strays(&self, [x, y]: [f32; 2]) -> bool {
        let [from_x, from_y] = self.start;
        (x - from_x).abs().max((y - from_y).abs()) >= SLOP
    }
}

/// A pointer that is down: where and over what, what it is about to do, and what follows it.
pub(super) struct Finger {
    pub(super) pointer: Pointer,
    pub(super) at: [f32; 2],
    pub(super) hit: Option<usize>,
    selects: bool,
    aim: Aim,
    drag: Option<Drag>,
}

impl Finger {
    /// The pane the pointer scrolls now.
    fn scrolls(&self) -> Option<usize> {
        match self.follower() {
            Some(Follower::Pane(pane)) => Some(pane),
            _ => None,
        }
    }

    pub(super) fn follower(&self) -> Option<Follower> {
        self.drag.as_ref()?.follower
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
pub(super) enum Follower {
    Pane(usize),
    Pan(NodeRef),
}

/// Where a pointer that something can follow went down and has been lately, and what follows it.
struct Drag {
    hit: Option<usize>,
    pane: Option<usize>,
    origin: [f32; 2],
    last: [f32; 2],
    follower: Option<Follower>,
    trail: Vec<(f64, [f32; 2])>,
}

/// What a move of the pointer did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moved {
    Nothing,
    Dragged,
    Panned(NodeRef, Pan),
}

/// What a pointer that moved leaves to be told outside the host.
#[derive(Default)]
pub(super) struct Told {
    released: [Option<NodeRef>; 2],
    panned: [Option<(NodeRef, Pan)>; 2],
    pub(super) pinched: Option<(NodeRef, Pinch)>,
}

/// What hears each node as it is touched.
#[derive(Default)]
pub(super) struct Listeners {
    pub(super) taps: FxHashMap<usize, Tap>,
    pub(super) presses: FxHashMap<usize, Press>,
    pub(super) links: FxHashMap<usize, Vec<Link>>,
    pub(super) holds: FxHashMap<usize, Tap>,
    pub(super) doubles: FxHashMap<usize, DoubleTap>,
    pub(super) steps: FxHashMap<usize, Step>,
    pub(super) pans: FxHashMap<usize, PanSpec>,
    pub(super) pinches: FxHashMap<usize, PinchHandler>,
}

/// The pointers that are down, and the last presses there were.
#[derive(Default)]
pub(super) struct Pointers {
    pub(super) fingers: Vec<Finger>,
    pub(super) pinch: Option<Pinching>,
    pub(super) last_presses: Presses,
}

impl Host {
    /// Whether a pointer scrolls a pane.
    pub(super) fn is_dragged(&self, pane: usize) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| finger.scrolls() == Some(pane))
    }

    /// Whether a pointer takes something along.
    pub(super) fn is_dragging(&self) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        self.is_pinching() || fingers.any(|finger| finger.follower().is_some())
    }

    /// Has no pointer scroll a pane that goes, nor one that began over it.
    pub(super) fn drop_drags_over(&mut self, pane: usize) {
        for finger in &mut self.pointers.fingers {
            let scrolls = finger.scrolls() == Some(pane);
            finger
                .drag
                .take_if(|drag| scrolls || drag.pane == Some(pane));
        }
    }

    /// Gives a field what a press at a point means to it, or takes the focus away; `true` for one.
    fn press_text(&mut self, scene: &Scene, [x, y]: [f32; 2], touch: bool, now: f64) -> bool {
        let last = self.pointers.last_presses;
        let near = Aim {
            start: last.place,
            ..Aim::default()
        };
        let again = last.count > 0 && now - last.at <= AGAIN && !near.strays([x, y]);
        self.pointers.last_presses = Presses {
            at: now,
            place: [x, y],
            count: if again { last.count + 1 } else { 1 },
        };
        if self.press_field(scene, [x, y], self.pointers.last_presses.count, touch) {
            return true;
        }
        let tapped = self.node_at(scene, x, y);
        if tapped.is_none_or(|node| self.handling(node, &self.listeners.taps).is_none()) {
            self.leave_field();
        }
        false
    }

    pub(super) fn ancestors(&self, node: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(node, |node| self.nodes.tree.parent(*node))
    }

    pub(super) fn node_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y)?;
        self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied()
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

    /// Gets ready to follow a pointer from where it is; `true` when it stopped coasting content.
    fn drag_from(
        &mut self,
        scene: &Scene,
        hit: Option<usize>,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> (Option<Drag>, bool) {
        let pane = match touch {
            true => self.pane_at(scene, at[0], at[1]),
            false => None,
        };
        let pans = self
            .ancestors(hit)
            .any(|node| self.listeners.pans.contains_key(&node));
        let drag = (pane.is_some() || pans).then(|| Drag {
            hit,
            pane,
            origin: at,
            last: at,
            follower: None,
            trail: vec![(now, at)],
        });
        (drag, pane.is_some_and(|pane| self.catch(pane)))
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
            if self
                .listeners
                .pans
                .get(&node)
                .is_some_and(|pan| pan.takes(axis, travel))
            {
                return Some(Follower::Pan(self.node_ref(node)));
            }
            let Some(pane) = self.panes.of_node[node].filter(|_| drag.pane.is_some()) else {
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
    pub(super) fn space_of(&self, node: usize) -> usize {
        let Some((layer, _)) = self.boxes.quads[node] else {
            return 0;
        };
        let pane = self.panes.of_layer.get(&layer).copied().unwrap_or(0);
        match self.panes.moved[node] == Some(pane) {
            true => self.panes[pane].parent,
            false => pane,
        }
    }

    /// Where the pointer has taken an element since it began to follow it.
    fn pan(&self, phase: PanPhase, target: NodeRef, drag: &Drag, now: f64) -> Pan {
        let space = self.space_of(target.node);
        let from = self.unturned(space, drag.origin);
        let to = self.unturned(space, drag.last);
        let frame = self.nodes.frames[target.node];
        Pan {
            phase,
            by: [to[0] - from[0], to[1] - from[1]],
            speed: match phase {
                PanPhase::Cancelled => [0.0, 0.0],
                _ => self.speed_along(space, &drag.trail, now),
            },
            size: [frame.w, frame.h],
        }
    }

    fn drag_move(&mut self, finger: &mut Finger, at: f64) -> Moved {
        let [x, y] = finger.at;
        let Some(mut drag) = finger.drag.take() else {
            return Moved::Nothing;
        };
        if drag.follower.is_none() {
            let [dx, dy] = [x - drag.origin[0], y - drag.origin[1]];
            if dx.abs().max(dy.abs()) < SLOP {
                finger.drag = Some(drag);
                return Moved::Nothing;
            }
            let follower = self.follower(&drag, [x, y]);
            let follows = |follower| {
                let mut others = self.pointers.fingers.iter();
                others.any(|other| other.follower() == Some(follower))
            };
            drag.follower = follower.filter(|follower| !follows(*follower));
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
        finger.drag = Some(drag);
        moved
    }

    /// How fast something was going in a pane's coordinates, over the last tenth of a second.
    pub(super) fn speed_along(
        &self,
        space: usize,
        trail: &[(f64, [f32; 2])],
        now: f64,
    ) -> [f32; 2] {
        let recent = trail.iter().find(|(then, _)| now - then <= TRAIL);
        let (Some(&(then, from)), Some(&(last, to))) = (recent, trail.last()) else {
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
    fn drag_end(&mut self, drag: Option<Drag>, now: f64) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = drag else {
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
                let [across, down] = self.speed_along(pane, &drag.trail, now);
                let speed = -self.panes[pane].axis.component(across, down);
                let returning = self.release_edge(pane, speed);
                let page = self.viewport_axis(pane);
                let current = &mut self.panes[pane];
                let flung = speed.is_finite() && speed.abs() >= FLING;
                let moving = match current.paged && page > 0.0 {
                    true if returning => true,
                    true => {
                        let at = current.scrolled / f64::from(page);
                        let to = match speed.is_finite() && speed.abs() >= PAGE_THROW {
                            true if speed > 0.0 => at.floor() + 1.0,
                            true => at.ceil() - 1.0,
                            false => at.round(),
                        };
                        let to = (to * f64::from(page)).clamp(0.0, current.extent);
                        let speed = if speed.is_finite() { speed } else { 0.0 };
                        current
                            .momentum
                            .toward((to - current.scrolled) as f32, speed)
                    }
                    false => returning || (flung && current.momentum.start(speed)),
                };
                if moving {
                    current.released_at = Some(now);
                }
                (moving, None)
            }
        }
    }

    /// The pointer was taken away: as `drag_end`, with no speed.
    fn drag_cancel(&mut self, drag: Option<Drag>) -> (bool, Option<(NodeRef, Pan)>) {
        let Some(drag) = drag else {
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

    /// Whether another pointer already taps or presses an element.
    fn is_aimed_at(&self, target: NodeRef) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| [finger.aim.tap, finger.aim.press].contains(&Some(target)))
    }

    /// What a pointer that went down over `hit` is about to do, if it did not stop a coast.
    fn aim(&self, scene: &Scene, hit: usize, at: [f32; 2], touch: bool, now: f64) -> Aim {
        let held = self.handling(hit, &self.listeners.holds);
        let text = self.field_at(scene, at[0], at[1]);
        let link = self.link_at(hit, at);
        let free = |target: &NodeRef| link.is_none() && !self.is_aimed_at(*target);
        Aim {
            tap: self.handling(hit, &self.listeners.taps).filter(free),
            twice: self.handling(hit, &self.listeners.doubles),
            press: self.handling(hit, &self.listeners.presses).filter(free),
            hold: held.map(|target| (target, now + HOLD)),
            text: text
                .filter(|_| touch && held.is_none())
                .map(|field| (self.node_ref(field), now + HOLD)),
            link,
            start: at,
            touch,
        }
    }

    /// Where a point of the window is from the middle of an element, as that was laid out.
    fn tapped(&self, target: NodeRef, at: [f32; 2]) -> Option<Tapped> {
        let node = target.node;
        let [x, y] = self.content_at(self.space_of(node), at)?;
        let frame = self.nodes.frames[node];
        Some(Tapped {
            about: [x - frame.x - frame.w / 2.0, y - frame.y - frame.h / 2.0],
            size: [frame.w, frame.h],
        })
    }

    /// Goes on with what a pointer does from where it is now.
    fn finger_moved(&mut self, finger: &mut Finger, now: f64) -> Told {
        if finger.selects && self.select_along(finger.at) {
            return Told::default();
        }
        if let Some(told) = self.pinch_moved(finger, now) {
            return told;
        }
        let moved = self.drag_move(finger, now);
        if finger.aim.strays(finger.at) {
            (finger.aim.hold, finger.aim.text) = (None, None);
        }
        if moved == Moved::Nothing {
            return Told::default();
        }
        self.pinch_lost(finger);
        Told {
            released: [std::mem::take(&mut finger.aim).press, None],
            panned: match moved {
                Moved::Panned(target, pan) => [Some((target, pan)), None],
                _ => [None, None],
            },
            pinched: None,
        }
    }

    /// Two fingers took an element: what each did alone is over.
    pub(super) fn let_go_alone(&mut self, finger: &mut Finger, told: &mut Told, now: f64) {
        let second = usize::from(told.released[0].is_some());
        told.released[second] = std::mem::take(&mut finger.aim).press;
        let drag = finger.drag.take();
        let panned = drag.as_ref().and_then(|drag| match drag.follower {
            Some(Follower::Pan(target)) if self.holds(target) => {
                let mut pan = self.pan(PanPhase::Released, target, drag, now);
                pan.speed = [0.0, 0.0];
                Some((target, pan))
            }
            _ => None,
        });
        if panned.is_none() {
            self.drag_cancel(drag);
        }
        let second = usize::from(told.panned[0].is_some());
        told.panned[second] = panned;
    }

    /// Has the finger that is left of two go on by itself, with nothing to tap.
    pub(super) fn go_on_alone(&mut self, scene: &Scene, pointer: Pointer, now: f64) {
        let mut fingers = self.pointers.fingers.iter();
        let Some(index) = fingers.position(|finger| finger.pointer == pointer) else {
            return;
        };
        let (hit, at) = (
            self.pointers.fingers[index].hit,
            self.pointers.fingers[index].at,
        );
        self.pointers.fingers[index].drag = self.drag_from(scene, hit, at, true, now).0;
    }

    /// The nearest of `node` and its ancestors that has a handler in `handlers`.
    fn handling<H>(&self, mut node: usize, handlers: &FxHashMap<usize, H>) -> Option<NodeRef> {
        loop {
            if handlers.contains_key(&node) {
                return Some(self.node_ref(node));
            }
            node = self.nodes.tree.parent(node)?;
        }
    }
}

/// Runs an element's handler outside the host, which it may come back into.
pub(super) fn call<H>(
    target: NodeRef,
    handlers: fn(&mut Host) -> &mut FxHashMap<usize, H>,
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
    call(target, |host| &mut host.listeners.taps, |tap| tap());
}

fn set_pressed(target: Option<NodeRef>, down: bool) {
    if let Some(target) = target {
        call(
            target,
            |host| &mut host.listeners.presses,
            |press| press(down),
        );
    }
}

/// Tells the elements a pointer moved, once the host is free.
pub(super) fn tell(told: Told) {
    for released in told.released {
        set_pressed(released, false);
    }
    for (target, pan) in told.panned.into_iter().flatten() {
        call(
            target,
            |host| &mut host.listeners.pans,
            |spec| (spec.handler)(pan),
        );
    }
    if let Some((target, pinch)) = told.pinched {
        call(
            target,
            |host| &mut host.listeners.pinches,
            |handler| handler(pinch),
        );
    }
}

/// The element a tap at the point goes to: the innermost one under it with `on_tap`.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    with(|host| host.handling(host.node_at(scene, x, y)?, &host.listeners.taps))
}

/// Shows what it presses, unless it stopped a coast; a mouse focuses a field, `true` if it writes.
pub(crate) fn finger_down(scene: &mut Scene, pointer: Pointer, at: [f32; 2], now: f64) -> bool {
    let touch = pointer != Pointer::Mouse;
    let (field, pressed) = with(|host| {
        host.pointers
            .fingers
            .retain(|finger| finger.pointer != pointer);
        let mut finger = Finger {
            pointer,
            at,
            hit: None,
            selects: true,
            aim: Aim::default(),
            drag: None,
        };
        if touch && host.grab_handle(at) {
            host.pointers.fingers.push(finger);
            return (false, None);
        }
        if !touch {
            host.put_handles_away();
        }
        let field = !touch && host.press_text(scene, at, false, now);
        finger.selects = field && host.pointers.last_presses.count == 1;
        if !touch {
            host.fields.selecting = host.fields.focused.filter(|_| finger.selects);
        }
        finger.hit = host.node_at(scene, at[0], at[1]);
        let (drag, caught) = host.drag_from(scene, finger.hit, at, touch, now);
        finger.drag = drag;
        finger.aim = match finger.hit.filter(|_| !caught) {
            Some(hit) => host.aim(scene, hit, at, touch, now),
            None => Aim {
                start: at,
                touch: touch && !caught,
                ..Aim::default()
            },
        };
        let pressed = finger.aim.press;
        host.pointers.fingers.push(finger);
        host.meet();
        (field && host.writing().is_some(), pressed)
    });
    set_pressed(pressed, true);
    field
}

/// The pointer moved; once something follows it, it neither taps nor shows anything pressed.
pub(crate) fn finger_move(pointer: Pointer, to: [f32; 2], now: f64) {
    let told = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        let mut finger = host.pointers.fingers.remove(index);
        finger.at = to;
        let told = host.finger_moved(&mut finger, now);
        host.pointers.fingers.insert(index, finger);
        Some(told)
    });
    tell(told.unwrap_or_default());
}

/// Lets go of what was pressed or panned, and taps; a finger that did not drag focuses a field.
pub(crate) fn finger_up(scene: &Scene, pointer: Pointer, at: [f32; 2], now: f64) -> Lifted {
    const STILL: Lifted = Lifted {
        coasting: false,
        field: false,
    };
    let finger = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        Some(host.pointers.fingers.remove(index))
    });
    let Some(finger) = finger else { return STILL };
    if finger.selects
        && let Some(from_hold) = with(Host::let_go_of_handle)
    {
        return Lifted {
            field: from_hold && with(|host| host.writing().is_some()),
            ..STILL
        };
    }
    if let Some(told) = with(|host| host.pinch_ended(scene, pointer, now)) {
        set_pressed(finger.aim.press, false);
        tell(told);
        return STILL;
    }
    let (coasting, panned, aim, field, twice) = with(|host| {
        if finger.selects {
            host.stop_selecting();
        }
        let (coasting, panned) = host.drag_end(finger.drag, now);
        let aim = finger.aim;
        let tapped = aim.touch && !aim.strays(at);
        let before = host.selection_now();
        let field = tapped && host.press_text(scene, at, true, now);
        if field {
            host.finger_left_text(before);
        }
        let field = field && host.writing().is_some();
        let still = !aim.strays(at) && host.pointers.last_presses.count == 2;
        let twice = aim.twice.filter(|_| still);
        let twice = twice.and_then(|target| Some((target, host.tapped(target, at)?)));
        (coasting, panned, aim, field, twice)
    });
    tell(Told {
        released: [aim.press, None],
        panned: [panned, None],
        pinched: None,
    });
    if let Some(target) = aim.tap
        && tappable_at(scene, at[0], at[1]) == Some(target)
    {
        tap(target);
    }
    let link_there = |host: &mut Host| host.link_at(host.node_at(scene, at[0], at[1])?, at);
    if let Some(link) = aim.link
        && with(link_there) == Some(link)
    {
        tap_link(link);
    }
    if let Some((target, tapped)) = twice {
        call(
            target,
            |host| &mut host.listeners.doubles,
            |tap| tap(tapped),
        );
    }
    Lifted { coasting, field }
}

/// The system took the pointers away: nothing is tapped or thrown. `true` when content springs back.
pub(crate) fn pointer_cancel() -> bool {
    let pinched = with(Host::pinch_cancelled);
    let mut springs = false;
    for finger in with(|host| std::mem::take(&mut host.pointers.fingers)) {
        let (returning, panned) = with(|host| {
            if finger.selects {
                host.stop_selecting();
                host.let_go_of_handle();
            }
            host.drag_cancel(finger.drag)
        });
        springs |= returning;
        tell(Told {
            released: [finger.aim.press, None],
            panned: [panned, None],
            pinched: None,
        });
    }
    tell(Told {
        pinched,
        ..Told::default()
    });
    springs
}

/// When a pointer that is down becomes a long press.
pub(crate) fn hold_due() -> Option<f64> {
    with(|host| {
        let due = host.pointers.fingers.iter().filter_map(|finger| {
            let element = finger.aim.hold.map(|(_, due)| due);
            element.or(finger.aim.text.map(|(_, due)| due))
        });
        due.min_by(f64::total_cmp)
    })
}

/// Tells what is under a pointer that it has been held long enough, and no tap follows; `true` then.
pub(crate) fn hold(now: f64) -> bool {
    let held = with(|host| {
        let is_due = |aimed: &Option<(NodeRef, f64)>| aimed.is_some_and(|(_, due)| now >= due);
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| {
            let aim = &finger.aim;
            is_due(&aim.hold) || is_due(&aim.text)
        })?;
        let mut finger = host.pointers.fingers.remove(index);
        let aim = std::mem::take(&mut finger.aim);
        let text = aim.text.filter(|_| is_due(&aim.text));
        if let Some((field, _)) = text.filter(|(field, _)| host.holds(*field)) {
            (finger.drag, finger.selects) = (None, true);
            host.hold_text(field.node, aim.start);
        }
        host.pointers.fingers.insert(index, finger);
        let element = aim.hold.filter(|_| is_due(&aim.hold));
        Some((element.map(|(target, _)| target), aim.press))
    });
    let Some((target, pressed)) = held else {
        return false;
    };
    set_pressed(pressed, false);
    if let Some(target) = target {
        call(target, |host| &mut host.listeners.holds, |hold| hold());
    }
    true
}

/// The only pointer of a test, which goes down.
#[cfg(test)]
pub(crate) fn pointer_down(scene: &mut Scene, x: f32, y: f32, touch: bool, now: f64) -> bool {
    let pointer = if touch {
        Pointer::Touch(0)
    } else {
        Pointer::Mouse
    };
    finger_down(scene, pointer, [x, y], now)
}

#[cfg(test)]
fn only_pointer() -> Pointer {
    with(|host| host.pointers.fingers.last().map(|finger| finger.pointer)).unwrap_or(Pointer::Mouse)
}

#[cfg(test)]
pub(crate) fn pointer_move(x: f32, y: f32, now: f64) {
    finger_move(only_pointer(), [x, y], now);
}

#[cfg(test)]
pub(crate) fn pointer_up(scene: &Scene, x: f32, y: f32, now: f64) -> Lifted {
    finger_up(scene, only_pointer(), [x, y], now)
}

#[cfg(test)]
pub(crate) fn drag_begin(scene: &Scene, x: f32, y: f32, at: f64) -> bool {
    with(|host| {
        let hit = host.node_at(scene, x, y);
        let (drag, caught) = host.drag_from(scene, hit, [x, y], true, at);
        host.pointers.fingers = vec![Finger {
            pointer: Pointer::Touch(0),
            at: [x, y],
            hit,
            selects: false,
            aim: Aim::default(),
            drag,
        }];
        caught
    })
}

#[cfg(test)]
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

#[cfg(test)]
pub(crate) fn drag_end(at: f64) -> bool {
    with(|host| {
        let finger = host.pointers.fingers.pop();
        host.drag_end(finger.and_then(|finger| finger.drag), at).0
    })
}
