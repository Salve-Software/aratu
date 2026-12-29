//! Elements that hear of the fingers in them, whoever has those, and that may take them.

use aratu_shell::Pointer;

use super::handlers::{GestureEvents, call, dispatch};
use super::touches::{Touch, TouchHolder, TouchPhase};
use super::{Finger, Holder};
use crate::host::nodes::NodeRef;
use crate::host::{Host, read, with};

pub(crate) type TouchListener = Box<dyn FnMut(Touch) -> bool>;

// The innermost hears first. Returns whether one of them has the finger.
pub(super) fn tell_listeners(pointer: Pointer, phase: TouchPhase, now: f64) -> bool {
    let mut place = 0;
    while let Some((target, touch)) = read(|host| host.heard_by(pointer, place, phase, now)) {
        let mut takes = false;
        call(
            target,
            |host| &mut host.handlers.listeners,
            |hear| takes = hear(touch),
        );
        if takes {
            dispatch(with(|host| host.give_finger(pointer, target, now)));
        }
        place += 1;
    }
    read(|host| {
        let finger = host.finger(pointer);
        finger.is_some_and(|finger| matches!(finger.holder, Some(Holder::Listener(_))))
    })
}

pub(super) fn place_heard(pointer: Pointer, at: [f32; 2]) -> bool {
    with(|host| {
        let finger = host.place_finger(pointer, at);
        finger.is_some_and(Finger::is_heard)
    })
}

impl Host {
    pub(super) fn listeners_around(&self, hit: Option<usize>) -> Vec<NodeRef> {
        let listeners = &self.handlers.listeners;
        if listeners.is_empty() {
            return Vec::new();
        }
        let around = self.ancestors(hit);
        let hears = |node: &usize| listeners.contains_key(node) && !self.takes_no_fingers(*node);
        let around = around.filter(hears);
        around.map(|node| self.node_ref(node)).collect()
    }

    fn place_finger(&mut self, pointer: Pointer, at: [f32; 2]) -> Option<&Finger> {
        let mut fingers = self.pointers.fingers.iter_mut();
        let finger = fingers.find(|finger| finger.pointer == pointer)?;
        finger.at = at;
        Some(finger)
    }

    pub(super) fn heard_fingers(&self) -> Vec<Pointer> {
        let fingers = self.pointers.fingers.iter();
        let heard = fingers.filter(|finger| finger.is_heard());
        heard.map(|finger| finger.pointer).collect()
    }

    fn finger(&self, pointer: Pointer) -> Option<&Finger> {
        let mut fingers = self.pointers.fingers.iter().map(Box::as_ref);
        fingers.find(|finger| finger.pointer == pointer)
    }

    fn heard_by(
        &self,
        pointer: Pointer,
        place: usize,
        phase: TouchPhase,
        now: f64,
    ) -> Option<(NodeRef, Touch)> {
        let finger = self.finger(pointer)?;
        let target = *finger.listeners.get(place)?;
        let holder = match finger.holder {
            Some(Holder::Listener(holder)) if holder == target => TouchHolder::Own,
            Some(_) => TouchHolder::Other,
            None if self.is_followed(finger) => TouchHolder::Other,
            None => TouchHolder::Nobody,
        };
        Some((target, self.touch_of(target, (phase, holder), finger, now)))
    }

    fn is_followed(&self, finger: &Finger) -> bool {
        finger.selects || finger.drag_target().is_some() || self.pinches_with(finger.pointer)
    }

    // What had it is told that it was cancelled. A listener keeps the one that it has, and a list
    // the one that stopped it.
    fn give_finger(&mut self, pointer: Pointer, target: NodeRef, now: f64) -> GestureEvents {
        let mut fingers = self.pointers.fingers.iter();
        let Some(index) = fingers.position(|finger| finger.pointer == pointer) else {
            return GestureEvents::default();
        };
        let had = &self.pointers.fingers[index];
        if had.has_stopped_a_scroll() || matches!(had.holder, Some(Holder::Listener(_))) {
            return GestureEvents::default();
        }
        let pinched = self.pinch_ended(pointer, now);
        let mut finger = self.pointers.fingers.remove(index);
        let touched = self.touched(TouchPhase::Cancelled, &finger, now).touched;
        if std::mem::take(&mut finger.selects) {
            self.stop_selecting();
            self.release_handle();
        }
        let ended = self.drag_cancel(finger.drag.take(), now);
        let pressed = std::mem::take(&mut finger.aim).press;
        finger.holder = Some(Holder::Listener(target));
        self.pointers.fingers.insert(index, finger);
        GestureEvents {
            touched,
            shared: ended.shared,
            pinched: pinched.and_then(|events| events.pinched),
            ..GestureEvents::of_finger(pressed, ended.panned)
        }
    }
}
