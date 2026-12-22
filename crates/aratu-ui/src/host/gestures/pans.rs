//! Elements that follow a pointer.

use aratu_layout::Axis;

use super::drags::{Drag, TRAIL};
use crate::host::Host;
use crate::host::nodes::NodeRef;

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

pub(crate) type PanHandler = Box<dyn FnMut(Pan)>;

/// The way an element is panned, whether it is for a pointer that went so far, and what hears it.
pub(crate) struct PanSpec {
    pub(crate) axis: PanAxis,
    pub(crate) when: Box<dyn Fn([f32; 2]) -> bool>,
    pub(crate) handler: PanHandler,
}

impl PanSpec {
    pub(crate) fn takes(&self, axis: Axis, travel: [f32; 2]) -> bool {
        self.axis.takes(axis) && (self.when)(travel)
    }
}

impl Host {
    /// The pane whose coordinates an element is moved in.
    pub(crate) fn space_of(&self, node: usize) -> usize {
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
    pub(crate) fn pan(&self, phase: PanPhase, target: NodeRef, drag: &Drag, now: f64) -> Pan {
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

    /// How fast something was going in a pane's coordinates, over the last tenth of a second.
    pub(crate) fn speed_along(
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
}
