//! Fingers that an element takes as soon as they go down.

use std::time::Duration;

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

/// A finger on an element, in points from its top left corner. It has a number for as long as it is
/// down, and `time` is since then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub phase: TouchPhase,
    pub holder: TouchHolder,
    pub finger: u32,
    pub at: [f32; 2],
    pub in_window: [f32; 2],
    pub time: Duration,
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
        let [x, y] = self.to_content(space, at).unwrap_or(at);
        let frame = self.nodes.frames[node];
        Touch {
            phase,
            holder,
            finger: match finger.pointer {
                Pointer::Mouse => 0,
                Pointer::Touch(number) => number,
            },
            at: [x - frame.x, y - frame.y],
            in_window: at,
            time: Duration::try_from_secs_f64(now - finger.down_at).unwrap_or_default(),
            size: [frame.w, frame.h],
        }
    }
}
