//! Turns pointer events into taps, presses, pans and scrolls.

pub(crate) mod drags;
pub(crate) mod handlers;
pub(crate) mod inner_drags;
pub(crate) mod pans;
pub(crate) mod targets;
mod touched;
pub(crate) mod touches;

use aratu_reactive::batch;
use aratu_scene::Scene;
use aratu_shell::Pointer;

use super::links::tap_link;
use super::nodes::NodeRef;
use super::pinches::ActivePinch;
use super::scrolling::WheelRun;
use super::{Host, with};
use drags::{Drag, DragOutcome, DragTarget};
use handlers::{GestureEvents, call, dispatch, press_outside, set_pressed, tap_at, tappable_at};
use inner_drags::SharedDrag;
use pans::{Pan, PanPhase, PanTarget};
use targets::{PressStreak, PressTargets, TapPosition};
use touches::TouchPhase;

pub(crate) struct Finger {
    pub(super) pointer: Pointer,
    pub(super) at: [f32; 2],
    pub(super) hit: Option<usize>,
    down_at: f64,
    selects: bool,
    taken_by: Option<NodeRef>,
    aim: PressTargets,
    pub(crate) drag: Option<Drag>,
}

impl Finger {
    pub(super) fn new(pointer: Pointer, at: [f32; 2], now: f64) -> Self {
        Self {
            pointer,
            at,
            hit: None,
            down_at: now,
            selects: false,
            taken_by: None,
            aim: PressTargets::default(),
            drag: None,
        }
    }

    fn scrolled_pane(&self) -> Option<usize> {
        match self.drag_target() {
            Some(DragTarget::Pane(pane)) => Some(pane),
            _ => None,
        }
    }

    pub(super) fn is_free(&self) -> bool {
        self.taken_by.is_none()
    }

    pub(super) fn drag_target(&self) -> Option<DragTarget> {
        self.drag.as_ref()?.target
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiftOutcome {
    pub(crate) is_scrolling: bool,
    pub(crate) focuses_field: bool,
}

#[derive(Default)]
pub(super) struct Pointers {
    pub(super) fingers: Vec<Finger>,
    pub(super) pinch: Option<ActivePinch>,
    pub(super) last_presses: PressStreak,
    pub(super) wheel: Option<WheelRun>,
}

struct TapOutcome {
    lifted: LiftOutcome,
    aim: PressTargets,
    panned: Option<(PanTarget, Pan)>,
    shared: Option<SharedDrag>,
    twice: Option<(NodeRef, TapPosition)>,
}

impl TapOutcome {
    fn finish(self, scene: &Scene, at: [f32; 2]) {
        dispatch(GestureEvents {
            shared: self.shared,
            ..GestureEvents::of_finger(self.aim.press, self.panned)
        });
        if let Some(target) = self.aim.tap
            && tappable_at(scene, at[0], at[1]) == Some(target)
        {
            tap_at(target, at);
        }
        let link_there = |host: &mut Host| host.link_at(host.node_at(scene, at[0], at[1])?, at);
        if let Some(link) = self.aim.link
            && with(link_there) == Some(link)
        {
            tap_link(link);
        }
        if let Some((target, tapped)) = self.twice {
            call(
                target,
                |host| &mut host.handlers.double_taps,
                |tap| tap(tapped),
            );
        }
    }
}

pub(crate) fn finger_down(scene: &mut Scene, pointer: Pointer, at: [f32; 2], now: f64) -> bool {
    press_outside(scene, at);
    let touch = pointer != Pointer::Mouse;
    let (field, touched, pressed) = with(|host| {
        host.pointers
            .fingers
            .retain(|finger| finger.pointer != pointer);
        let mut finger = Finger::new(pointer, at, now);
        if touch && host.grab_handle(at) {
            finger.selects = true;
            host.pointers.fingers.push(finger);
            return (false, GestureEvents::default(), None);
        }
        finger.hit = host.node_at(scene, at[0], at[1]);
        if let Some(target) = host.who_takes_touch(finger.hit) {
            finger.taken_by = Some(target);
            let began = host.touched(TouchPhase::Began, &finger, now);
            host.pointers.fingers.push(finger);
            return (false, began, None);
        }
        if !touch {
            host.hide_handles();
        }
        let field = !touch && host.press_field_at(scene, at, false, now);
        finger.selects = field && host.pointers.last_presses.count == 1;
        if !touch {
            host.fields.selecting = host.fields.focused.filter(|_| finger.selects);
        }
        let (drag, caught) = host.start_drag(finger.hit, at, touch, now);
        finger.drag = drag;
        finger.aim = match finger.hit.filter(|_| !caught) {
            Some(hit) => host.press_targets(scene, hit, at, touch, now),
            None => PressTargets {
                start: at,
                touch: touch && !caught,
                ..PressTargets::default()
            },
        };
        let pressed = finger.aim.press;
        host.pointers.fingers.push(finger);
        host.start_pinch();
        let focuses = field && host.editing_field().is_some();
        (focuses, GestureEvents::default(), pressed)
    });
    dispatch(touched);
    set_pressed(pressed, true);
    field
}

pub(crate) fn finger_move(pointer: Pointer, to: [f32; 2], now: f64) {
    let events = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        let mut finger = host.pointers.fingers.remove(index);
        finger.at = to;
        let events = host.finger_moved(&mut finger, now);
        host.pointers.fingers.insert(index, finger);
        Some(events)
    });
    dispatch(events.unwrap_or_default());
}

pub(crate) fn finger_traced(pointer: Pointer, points: impl Iterator<Item = ([f32; 2], f64)>) {
    batch(|| points.for_each(|(to, now)| finger_move(pointer, to, now)));
}

pub(crate) fn is_taken(pointer: Pointer) -> bool {
    with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        fingers.any(|finger| finger.pointer == pointer && !finger.is_free())
    })
}

pub(crate) fn finger_up(scene: &Scene, pointer: Pointer, at: [f32; 2], now: f64) -> LiftOutcome {
    let finger = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        Some(host.pointers.fingers.remove(index))
    });
    let Some(mut finger) = finger else {
        return LiftOutcome::default();
    };
    if !finger.is_free() {
        finger.at = at;
        dispatch(with(|host| host.touched(TouchPhase::Ended, &finger, now)));
        return LiftOutcome::default();
    }
    if finger.selects
        && let Some(from_hold) = with(Host::release_handle)
    {
        return LiftOutcome {
            focuses_field: from_hold && with(|host| host.editing_field().is_some()),
            ..LiftOutcome::default()
        };
    }
    if let Some(events) = with(|host| host.pinch_ended(pointer, now)) {
        set_pressed(finger.aim.press, false);
        dispatch(events);
        return LiftOutcome::default();
    }
    let release = with(|host| host.lift(scene, finger, at, now));
    let lifted = release.lifted;
    release.finish(scene, at);
    lifted
}

pub(crate) fn pointer_cancel(now: f64) -> bool {
    let pinched = with(Host::pinch_cancelled);
    let mut springs = false;
    for finger in with(|host| std::mem::take(&mut host.pointers.fingers)) {
        if !finger.is_free() {
            dispatch(with(|host| {
                host.touched(TouchPhase::Cancelled, &finger, now)
            }));
            continue;
        }
        let ended = with(|host| {
            if finger.selects {
                host.stop_selecting();
                host.release_handle();
            }
            host.drag_cancel(finger.drag, now)
        });
        springs |= ended.is_scrolling;
        dispatch(GestureEvents {
            shared: ended.shared,
            ..GestureEvents::of_finger(finger.aim.press, ended.panned)
        });
    }
    dispatch(GestureEvents::of_pinch(pinched));
    springs
}

pub(crate) fn next_long_press() -> Option<f64> {
    with(|host| {
        let due = host.pointers.fingers.iter().filter_map(|finger| {
            let element = finger.aim.long_press.map(|(_, due)| due);
            element.or(finger.aim.text.map(|(_, due)| due))
        });
        due.min_by(f64::total_cmp)
    })
}

pub(crate) fn fire_long_presses(now: f64) -> bool {
    let held = with(|host| {
        let is_due = |aimed: &Option<(NodeRef, f64)>| aimed.is_some_and(|(_, due)| now >= due);
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| {
            let aim = &finger.aim;
            is_due(&aim.long_press) || is_due(&aim.text)
        })?;
        let mut finger = host.pointers.fingers.remove(index);
        let aim = std::mem::take(&mut finger.aim);
        let text = aim.text.filter(|_| is_due(&aim.text));
        if let Some((field, _)) = text.filter(|(field, _)| host.is_there(*field)) {
            (finger.drag, finger.selects) = (None, true);
            host.long_press_text(field.node, aim.start);
        }
        let element = aim.long_press.filter(|_| is_due(&aim.long_press));
        let element = element.map(|(target, _)| target);
        let element = element.filter(|target| host.is_there(*target));
        let dragged = element.and_then(|element| host.drag_after_hold(&mut finger, element, now));
        host.pointers.fingers.insert(index, finger);
        Some((element, aim.press, dragged))
    });
    let Some((target, pressed, dragged)) = held else {
        return false;
    };
    dispatch(GestureEvents::of_finger(pressed, dragged));
    if let Some(target) = target {
        call(
            target,
            |host| &mut host.handlers.long_presses,
            |hold| hold(),
        );
    }
    true
}

impl Host {
    fn finger_moved(&mut self, finger: &mut Finger, now: f64) -> GestureEvents {
        if !finger.is_free() {
            return self.touched(TouchPhase::Moved, finger, now);
        }
        if finger.selects && self.extend_selection(finger.at) {
            return GestureEvents::default();
        }
        if let Some(events) = self.pinch_moved(finger, now) {
            return events;
        }
        let moved = self.drag_move(finger, now);
        if finger.aim.is_past_slop(finger.at) {
            (finger.aim.long_press, finger.aim.text) = (None, None);
        }
        if moved == DragOutcome::Nothing {
            return GestureEvents::default();
        }
        self.cancel_pinch(finger);
        let released = std::mem::take(&mut finger.aim).press;
        match moved {
            DragOutcome::Panned(target, pan) => {
                GestureEvents::of_finger(released, Some((target, pan)))
            }
            DragOutcome::Shared(drag) => GestureEvents {
                shared: Some(drag),
                ..GestureEvents::of_finger(released, None)
            },
            _ => GestureEvents::of_finger(released, None),
        }
    }

    fn lift(&mut self, scene: &Scene, finger: Finger, at: [f32; 2], now: f64) -> TapOutcome {
        if finger.selects {
            self.stop_selecting();
        }
        let ended = self.drag_end(finger.drag, now);
        let mut aim = finger.aim;
        let stays = !aim.is_past_slop(at);
        if finger.selects && !stays {
            aim.tap = None;
            aim.link = None;
        }
        let before = self.current_selection();
        let field = aim.touch && stays && self.press_field_at(scene, at, true, now);
        if field {
            self.show_handles(before);
        }
        let again = stays && self.pointers.last_presses.count == 2;
        let twice = aim
            .double_tap
            .filter(|target| again && self.is_there(*target));
        TapOutcome {
            lifted: LiftOutcome {
                is_scrolling: ended.is_scrolling,
                focuses_field: field && self.editing_field().is_some(),
            },
            panned: ended.panned,
            shared: ended.shared,
            twice: twice.and_then(|target| Some((target, self.tap_position(target, at)?))),
            aim,
        }
    }

    pub(super) fn cancel_single_gestures(
        &mut self,
        finger: &mut Finger,
        events: &mut GestureEvents,
        now: f64,
    ) {
        let second = usize::from(events.released[0].is_some());
        events.released[second] = std::mem::take(&mut finger.aim).press;
        let drag = finger.drag.take();
        let panned = drag.as_ref().and_then(|drag| match drag.target {
            Some(DragTarget::Pan(target)) if self.is_alive(target.element) => {
                let mut pan = self.pan(PanPhase::Released, target.element, drag, now);
                pan.speed = [0.0, 0.0];
                Some((target, pan))
            }
            _ => None,
        });
        if panned.is_none() {
            let ended = self.drag_cancel(drag, now);
            events.shared = events.shared.take().or(ended.shared);
        }
        let second = usize::from(events.panned[0].is_some());
        events.panned[second] = panned;
    }

    pub(super) fn resume_single_gesture(&mut self, pointer: Pointer, now: f64) {
        let mut fingers = self.pointers.fingers.iter();
        let Some(index) = fingers.position(|finger| finger.pointer == pointer) else {
            return;
        };
        let Finger { hit, at, .. } = self.pointers.fingers[index];
        let (drag, _) = self.start_drag(hit, at, true, now);
        self.pointers.fingers[index].drag = drag;
    }
}
