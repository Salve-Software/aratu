//! Fingers that an element takes as soon as they go down.

use std::time::Duration;

use aratu_scene::Rect;
use aratu_shell::Pointer;

use super::handlers::GestureEvents;
use super::{Finger, Holder};
use crate::host::Host;
use crate::host::nodes::NodeRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// Who has a finger, seen from an element that hears of it: nobody yet, the element, or something
/// else that scrolls, pans or took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchHolder {
    Nobody,
    Own,
    Other,
}

/// A finger on an element, in points from its top left corner, `time` after it went down. What is drawn
/// goes `ahead`, where it will be as the frame shows, and `taps` is 2 if it may tap a second time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub phase: TouchPhase,
    pub holder: TouchHolder,
    pub finger: u32,
    pub at: [f32; 2],
    pub ahead: [f32; 2],
    pub in_window: [f32; 2],
    pub time: Duration,
    pub taps: u32,
    pub size: [f32; 2],
}

pub(crate) type TouchHandler = Box<dyn FnMut(Touch)>;

impl Host {
    pub(crate) fn who_takes_touch(&self, hit: Option<usize>) -> Option<NodeRef> {
        let handlers = &self.handlers;
        let takes_less = |node: usize| {
            handlers.takes_gestures(node)
                || self.fields.by_node.contains_key(&node)
                || self
                    .panes
                    .of_node
                    .get(node)
                    .is_some_and(|pane| self.takes_drags(pane))
        };
        let mut nodes = self.ancestors(hit);
        let nearest = nodes.find(|node| handlers.touches.contains_key(node) || takes_less(*node));
        let taker = nearest.filter(|node| handlers.touches.contains_key(node));
        let taker = taker.filter(|node| !self.takes_no_fingers(*node));
        taker.map(|node| self.node_ref(node))
    }

    pub(super) fn lead_finger(
        &mut self,
        pointer: Pointer,
        (to, now): ([f32; 2], f64),
        seen: Option<f64>,
    ) {
        let mut fingers = self.pointers.fingers.iter_mut();
        if let Some(finger) = fingers.find(|finger| finger.pointer == pointer) {
            finger.lead.add(to, now);
            if let Some(seen) = seen {
                finger.lead.set_seen(seen);
            }
        }
    }

    pub(super) fn fingers_led_as_a_frame_begins(
        &mut self,
        seen: Option<f64>,
    ) -> Vec<GestureEvents> {
        let mut fingers = std::mem::take(&mut self.pointers.fingers);
        let mut told = Vec::new();
        for finger in &mut fingers {
            if finger.lead.changes_as_a_frame_begins(seen) {
                let moved_at = finger.lead.moved_at();
                told.push(self.touched(TouchPhase::Moved, finger, moved_at));
            }
        }
        self.pointers.fingers = fingers;
        told
    }

    pub(super) fn touched(&self, phase: TouchPhase, finger: &Finger, now: f64) -> GestureEvents {
        let Some(Holder::Touched(target)) = finger.holder else {
            return GestureEvents::default();
        };
        let touch = self.touch_of(target, (phase, TouchHolder::Own), finger, now);
        GestureEvents {
            touched: Some((target, touch)),
            ..GestureEvents::default()
        }
    }

    pub(super) fn touch_of(
        &self,
        target: NodeRef,
        (phase, holder): (TouchPhase, TouchHolder),
        finger: &Finger,
        now: f64,
    ) -> Touch {
        let (node, at) = (target.node, finger.at);
        let space = self
            .panes
            .moved
            .get(node)
            .unwrap_or_else(|| self.containing_pane(node));
        let frame = self.nodes.frames[node];
        let inside = |at: [f32; 2]| {
            let [x, y] = self.to_content(space, at).unwrap_or(at);
            self.point_in(node, [x - frame.x, y - frame.y])
        };
        let in_window = self.frame_for_app(Rect::new(at[0], at[1], 0.0, 0.0));
        let is_led = (phase, holder) == (TouchPhase::Moved, TouchHolder::Own);
        let ahead = finger.lead.told().filter(|_| is_led);
        Touch {
            phase,
            holder,
            finger: match finger.pointer {
                Pointer::Mouse => 0,
                Pointer::Touch(number) => number,
            },
            at: inside(at),
            ahead: inside(ahead.unwrap_or(at)),
            in_window: [in_window.x, in_window.y],
            time: Duration::try_from_secs_f64(now - finger.down_at).unwrap_or_default(),
            taps: finger.taps,
            size: [frame.w, frame.h],
        }
    }
}
