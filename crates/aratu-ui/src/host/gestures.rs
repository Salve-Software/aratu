//! Turns pointer events into taps, presses, pans and scrolls.

pub(crate) mod drags;
pub(crate) mod handlers;
pub(crate) mod inner_drags;
mod lead;
pub(crate) mod listeners;
pub(crate) mod pans;
#[cfg(feature = "hosted")]
mod taken;
pub(crate) mod targets;
pub(crate) mod touched;
pub(crate) mod touches;

use std::cell::Cell;

use aratu_reactive::batch;
use aratu_scene::Scene;
use aratu_shell::Pointer;

use super::links::tap_link;
use super::nodes::NodeRef;
use super::pinches::ActivePinch;
use super::scrolling::WheelRun;
use super::{Host, read, with};
use drags::{Drag, DragOutcome, DragTarget};
use handlers::{GestureEvents, call, dispatch, press_outside, set_pressed, tap_at, tappable_at};
use inner_drags::SharedDrag;
use lead::Lead;
use listeners::{place_heard, tell_listeners};
use pans::{Pan, PanPhase, PanTarget};
use targets::{PressStreak, PressTargets, TapPosition};
use touches::TouchPhase;

// Who has taken a finger, until it lifts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Touched(NodeRef),
    Listener(NodeRef),
}

pub(crate) struct Finger {
    pub(super) pointer: Pointer,
    pub(super) at: [f32; 2],
    pub(super) hit: Option<usize>,
    down_at: f64,
    taps: u32,
    selects: bool,
    holder: Option<Holder>,
    listeners: Vec<NodeRef>,
    aim: PressTargets,
    pub(crate) drag: Option<Drag>,
    lead: Lead,
}

impl Finger {
    pub(super) fn new(pointer: Pointer, at: [f32; 2], now: f64) -> Self {
        Self {
            pointer,
            at,
            hit: None,
            down_at: now,
            taps: 1,
            selects: false,
            holder: None,
            listeners: Vec::new(),
            aim: PressTargets::default(),
            drag: None,
            lead: Lead::default(),
        }
    }

    fn scrolled_pane(&self) -> Option<usize> {
        match self.drag_target() {
            Some(DragTarget::Pane(pane)) => Some(pane),
            _ => None,
        }
    }

    pub(super) fn is_free(&self) -> bool {
        self.holder.is_none()
    }

    fn is_heard(&self) -> bool {
        !self.listeners.is_empty()
    }

    pub(super) fn drag_target(&self) -> Option<DragTarget> {
        self.drag.as_ref()?.target
    }

    pub(super) fn decided_target(&self) -> Option<DragTarget> {
        self.drag.as_ref()?.decided_target()
    }

    fn has_stopped_a_scroll(&self) -> bool {
        self.drag.as_ref().is_some_and(Drag::has_stopped_a_scroll)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiftOutcome {
    pub(crate) is_scrolling: bool,
    pub(crate) focuses_field: bool,
}

#[derive(Default)]
pub(super) struct Pointers {
    #[expect(clippy::vec_box, reason = "each is taken out while it is followed")]
    pub(super) fingers: Vec<Box<Finger>>,
    pub(super) pinch: Option<ActivePinch>,
    pub(super) last_presses: Cell<PressStreak>,
    pub(super) wheel: Option<WheelRun>,
}

struct TapOutcome {
    lifted: LiftOutcome,
    aim: PressTargets,
    is_again: bool,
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
            && read(|host| host.took_first_tap(target, self.is_again))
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
    let finger = Finger::new(pointer, at, now);
    let grabs_handle = with(|host| host.add_finger(scene, finger));
    if grabs_handle || tell_listeners(pointer, TouchPhase::Began, now) {
        return false;
    }
    let (focuses_field, touched, pressed) =
        with(|host| host.finger_pressed(scene, pointer, now)).unwrap_or_default();
    dispatch(touched);
    set_pressed(pressed, true);
    focuses_field
}

pub(crate) fn finger_move(pointer: Pointer, to: [f32; 2], now: f64) {
    if place_heard(pointer, to) && tell_listeners(pointer, TouchPhase::Moved, now) {
        return;
    }
    let events = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        let mut finger = host.pointers.fingers.remove(index);
        finger.at = to;
        let events = host.finger_moved(&mut finger, now);
        host.pointers.fingers.insert(index, finger);
        Some(events)
    });
    if let Some(events) = events {
        dispatch(events);
    }
}

pub(crate) fn finger_traced(
    pointer: Pointer,
    points: impl Iterator<Item = ([f32; 2], f64)>,
    seen: Option<f64>,
) {
    let mut points = points.peekable();
    batch(|| {
        while let Some((to, now)) = points.next() {
            let seen = seen.filter(|_| points.peek().is_none());
            with(|host| host.lead_finger(pointer, (to, now), seen));
            finger_move(pointer, to, now);
        }
    });
}

pub(crate) fn leads_go_on(seen: Option<f64>) -> bool {
    let does_any_lead = |host: &Host| {
        let mut fingers = host.pointers.fingers.iter();
        fingers.any(|finger| finger.lead.is_ahead_or_new())
    };
    if !read(does_any_lead) {
        return false;
    }
    let told = with(|host| host.fingers_led_as_a_frame_begins(seen));
    batch(|| told.into_iter().for_each(dispatch));
    read(does_any_lead)
}

pub(crate) fn is_taken(pointer: Pointer) -> bool {
    read(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let is_touched = |finger: &Finger| matches!(finger.holder, Some(Holder::Touched(_)));
        fingers.any(|finger| finger.pointer == pointer && is_touched(finger))
    })
}

pub(crate) fn is_any_finger_down() -> bool {
    read(|host| !host.pointers.fingers.is_empty())
}

#[cfg(feature = "hosted")]
pub(crate) fn takes_drag(scene: &Scene, at: [f32; 2], travel: [f32; 2]) -> bool {
    read(|host| host.takes_drag(scene, at, travel))
}

pub(crate) fn finger_up(scene: &Scene, pointer: Pointer, at: [f32; 2], now: f64) -> LiftOutcome {
    if place_heard(pointer, at) {
        tell_listeners(pointer, TouchPhase::Ended, now);
    }
    let Some(mut finger) = with(|host| host.take_finger(pointer)) else {
        return LiftOutcome::default();
    };
    if !finger.is_free() {
        finger.at = at;
        dispatch(read(|host| host.touched(TouchPhase::Ended, &finger, now)));
        return LiftOutcome::default();
    }
    if finger.selects
        && let Some(from_hold) = with(Host::release_handle)
    {
        return LiftOutcome {
            focuses_field: from_hold && read(|host| host.editing_field().is_some()),
            ..LiftOutcome::default()
        };
    }
    if let Some(events) = with(|host| host.pinch_ended(pointer, now)) {
        set_pressed(finger.aim.press, false);
        dispatch(events);
        return LiftOutcome::default();
    }
    let release = with(|host| host.lift(scene, *finger, at, now));
    let lifted = release.lifted;
    release.finish(scene, at);
    lifted
}

pub(crate) fn pointer_cancel(now: f64) -> bool {
    for pointer in read(Host::heard_fingers) {
        tell_listeners(pointer, TouchPhase::Cancelled, now);
    }
    let pinched = with(Host::pinch_cancelled);
    let mut springs = false;
    for mut finger in with(|host| std::mem::take(&mut host.pointers.fingers)) {
        if !finger.is_free() {
            dispatch(read(|host| {
                host.touched(TouchPhase::Cancelled, &finger, now)
            }));
            continue;
        }
        let ended = with(|host| {
            if finger.selects {
                host.stop_selecting();
                host.release_handle();
            }
            host.drag_cancel(finger.drag.take(), now)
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

// Whoever looks before the next tap does not tap twice.
pub(crate) fn end_streak() {
    read(|host| host.pointers.last_presses.take());
}

pub(crate) fn count_hold_from(pointer: Pointer, heard: f64) {
    with(|host| {
        let mut fingers = host.pointers.fingers.iter_mut();
        if let Some(finger) = fingers.find(|finger| finger.pointer == pointer) {
            finger.aim.hold_from(heard);
        }
    });
}

pub(crate) fn fire_long_presses(now: f64) -> bool {
    let is_due = |aimed: &Option<(NodeRef, f64)>| aimed.is_some_and(|(_, due)| now >= due);
    let is_held = |finger: &Finger| is_due(&finger.aim.long_press) || is_due(&finger.aim.text);
    let held = |host: &Host| {
        let mut fingers = host.pointers.fingers.iter();
        fingers.position(|finger| is_held(finger))
    };
    let Some(index) = read(held) else {
        return false;
    };
    let held = with(|host| {
        if host.pointers.fingers[index].aim.waits_for_lift(now) {
            return None;
        }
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
        let held = element.and_then(|target| Some((target, host.tap_position(target, aim.start)?)));
        host.pointers.fingers.insert(index, finger);
        Some((held, aim.press, dragged))
    });
    let Some((held, pressed, dragged)) = held else {
        return false;
    };
    dispatch(GestureEvents::of_finger(pressed, dragged));
    if let Some((target, place)) = held {
        call(
            target,
            |host| &mut host.handlers.long_presses,
            |hold| hold(place),
        );
    }
    true
}

impl Host {
    pub(super) fn next_long_press(&self) -> Option<f64> {
        let due = self.pointers.fingers.iter().filter_map(|finger| {
            let element = finger.aim.long_press.map(|(_, due)| due);
            element.or(finger.aim.text.map(|(_, due)| due))
        });
        due.min_by(f64::total_cmp)
    }

    // Returns whether it goes to a handle of the selected text, which is over the app.
    fn add_finger(&mut self, scene: &Scene, mut finger: Finger) -> bool {
        let fingers = &mut self.pointers.fingers;
        fingers.retain(|other| other.pointer != finger.pointer);
        finger.taps = self.count_of_press(finger.at, finger.down_at);
        finger.selects = finger.pointer != Pointer::Mouse && self.grab_handle(finger.at);
        if !finger.selects {
            finger.hit = self.node_at(scene, finger.at[0], finger.at[1]);
            finger.listeners = self.listeners_around(finger.hit);
            finger.drag = self.stop_scroll_under(&finger);
        }
        let grabs_handle = finger.selects;
        self.pointers.fingers.push(Box::new(finger));
        grabs_handle
    }

    fn finger_pressed(
        &mut self,
        scene: &Scene,
        pointer: Pointer,
        now: f64,
    ) -> Option<(bool, GestureEvents, Option<NodeRef>)> {
        let mut finger = self.take_finger(pointer)?;
        let (at, touch) = (finger.at, pointer != Pointer::Mouse);
        if finger.has_stopped_a_scroll() {
            finger.aim.start = at;
            self.pointers.fingers.push(finger);
            self.start_pinch();
            return None;
        }
        if finger.is_heard() {
            finger.hit = self.node_at(scene, at[0], at[1]);
        }
        if let Some(target) = self.who_takes_touch(finger.hit) {
            finger.holder = Some(Holder::Touched(target));
            let began = self.touched(TouchPhase::Began, &finger, now);
            self.pointers.fingers.push(finger);
            return Some((false, began, None));
        }
        if !touch {
            self.hide_handles();
        }
        let field = !touch && self.press_field_at(scene, at, false, now);
        finger.selects = field && self.pointers.last_presses.get().count == 1;
        if !touch {
            self.fields.selecting = self.fields.focused.filter(|_| finger.selects);
        }
        finger.drag = self.start_drag(finger.hit, at, touch, now);
        finger.aim = match finger.hit {
            Some(hit) => self.press_targets(scene, hit, at, touch, now),
            None => PressTargets {
                start: at,
                touch,
                ..PressTargets::default()
            },
        };
        let pressed = finger.aim.press;
        self.pointers.fingers.push(finger);
        self.start_pinch();
        let focuses_field = field && self.editing_field().is_some();
        Some((focuses_field, GestureEvents::default(), pressed))
    }

    fn take_finger(&mut self, pointer: Pointer) -> Option<Box<Finger>> {
        let mut fingers = self.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        Some(self.pointers.fingers.remove(index))
    }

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
            return self.press_or_leave(finger);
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
        let count = if stays {
            self.pointers.last_presses.get().count
        } else {
            1
        };
        let twice = aim
            .double_tap
            .filter(|target| count.is_multiple_of(2) && self.is_there(*target));
        TapOutcome {
            lifted: LiftOutcome {
                is_scrolling: ended.is_scrolling,
                focuses_field: field && self.editing_field().is_some(),
            },
            panned: ended.panned,
            shared: ended.shared,
            twice: twice.and_then(|target| Some((target, self.tap_position(target, at)?))),
            is_again: count > 1,
            aim,
        }
    }

    // As a lift does, which taps nothing outside of the element.
    fn press_or_leave(&self, finger: &mut Finger) -> GestureEvents {
        let aim = &mut finger.aim;
        let is_over = |target: &NodeRef| self.is_over(*target, finger.at);
        if let Some(target) = aim.left.take_if(|target| is_over(target)) {
            aim.press = Some(target);
            return GestureEvents {
                pressed: Some(target),
                ..GestureEvents::default()
            };
        }
        let left = aim.press.take_if(|target| !is_over(target));
        aim.left = aim.left.or(left);
        GestureEvents::of_finger(left, None)
    }

    pub(super) fn cancel_single_gestures(
        &mut self,
        finger: &mut Finger,
        events: &mut GestureEvents,
        now: f64,
    ) {
        let second = usize::from(events.released[0].is_some());
        events.released[second] = std::mem::take(&mut finger.aim).press;
        let mut drag = finger.drag.take();
        let panned = drag.as_mut().and_then(|drag| match drag.target {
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
        let Finger { hit, at, .. } = *self.pointers.fingers[index];
        self.pointers.fingers[index].drag = self.start_drag(hit, at, true, now);
    }
}
