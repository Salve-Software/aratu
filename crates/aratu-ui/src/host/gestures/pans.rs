use aratu_layout::Axis;
use aratu_scene::Rect;

use super::drags::{Drag, DragTarget, VELOCITY_WINDOW};
use crate::host::nodes::NodeRef;
use crate::host::{Host, with};

/// The direction a drag must have to start a pan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanAxis {
    Horizontal,
    Vertical,
    Left,
    Right,
    Up,
    Down,
    Any,
}

pub(crate) fn pass_pan(from: NodeRef, to: NodeRef) -> Option<[f32; 2]> {
    with(|host| host.pass_pan(from, to))
}

impl PanAxis {
    fn allows(self, [across, down]: [f32; 2]) -> bool {
        let is_level = Axis::dominant(across, down) == Axis::Horizontal;
        match self {
            Self::Horizontal => is_level,
            Self::Vertical => !is_level,
            Self::Left => is_level && across < 0.0,
            Self::Right => is_level && across > 0.0,
            Self::Up => !is_level && down < 0.0,
            Self::Down => !is_level && down > 0.0,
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

/// A pan, in points and points a second. The finger went down at `from` and is `at`, in the element.
/// It went `by` since the drag was taken for a pan, and `step` since the handler was called last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pan {
    pub phase: PanPhase,
    pub from: [f32; 2],
    pub at: [f32; 2],
    pub by: [f32; 2],
    pub step: [f32; 2],
    pub speed: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PanTarget {
    pub(crate) element: NodeRef,
    pub(crate) was_held: bool,
}

pub(crate) type PanHandler = Box<dyn FnMut(Pan)>;

pub(crate) struct PanSpec {
    pub(crate) axis: PanAxis,
    pub(crate) when: Box<dyn Fn([f32; 2]) -> bool>,
    pub(crate) handler: PanHandler,
}

impl PanSpec {
    pub(crate) fn accepts(&self, travel: [f32; 2]) -> bool {
        self.axis.allows(travel) && (self.when)(travel)
    }
}

impl Host {
    // Has a finger that drags something in an element go on with another one, also if the first is gone.
    // Returns where the finger is in the app.
    fn pass_pan(&mut self, from: NodeRef, to: NodeRef) -> Option<[f32; 2]> {
        let is_from = |element: NodeRef| {
            element == from
                || self.is_alive(from)
                    && self.is_alive(element)
                    && self.is_within(element.node, from.node)
        };
        let drags = self.pointers.fingers.iter().enumerate();
        let (at, drag) = drags
            .filter_map(|(at, finger)| Some((at, finger.drag.as_ref()?)))
            .find(|(_, drag)| match drag.target {
                Some(DragTarget::Pan(target)) => is_from(target.element),
                _ => false,
            })?;
        let [x, y] = drag.last;
        let taken = DragTarget::Pan(PanTarget {
            element: to,
            was_held: true,
        });
        if let Some(drag) = &mut self.pointers.fingers[at].drag {
            drag.target = Some(taken);
        }
        let Rect { x, y, .. } = self.frame_for_app(Rect::new(x, y, 0.0, 0.0));
        Some([x, y])
    }

    pub(crate) fn containing_pane(&self, node: usize) -> usize {
        let Some((layer, _)) = self.boxes.quads[node] else {
            return 0;
        };
        let pane = self.panes.of_layer.get(layer).unwrap_or(0);
        if self.panes.moved.get(node) == Some(pane) {
            self.panes[pane].parent
        } else {
            pane
        }
    }

    pub(crate) fn pan(&self, phase: PanPhase, target: NodeRef, drag: &mut Drag, now: f64) -> Pan {
        let space = self.containing_pane(target.node);
        let to = self.to_pane(space, drag.last);
        let since = |point: [f32; 2]| {
            let [x, y] = self.to_pane(space, point);
            [to[0] - x, to[1] - y]
        };
        let told = std::mem::replace(&mut drag.told, drag.last);
        let frame = self.nodes.frames[target.node];
        let own = self.panes.moved.get(target.node).unwrap_or(space);
        let on_element = |point: [f32; 2]| {
            let [x, y] = self.to_content(own, point).unwrap_or(point);
            self.point_in(target.node, [x - frame.x, y - frame.y])
        };
        let way = |by: [f32; 2]| self.turned_in(target.node, by);
        Pan {
            phase,
            from: on_element(drag.down),
            at: on_element(drag.last),
            by: way(since(drag.origin)),
            step: way(since(told)),
            speed: match phase {
                PanPhase::Cancelled => [0.0, 0.0],
                _ => way(self.velocity_in(space, &drag.trail, now)),
            },
            size: [frame.w, frame.h],
        }
    }

    pub(crate) fn velocity_in(
        &self,
        space: usize,
        trail: &[(f64, [f32; 2])],
        now: f64,
    ) -> [f32; 2] {
        let recent = trail.iter().find(|(then, _)| now - then <= VELOCITY_WINDOW);
        let (Some(&(then, from)), Some(&(last, to))) = (recent, trail.last()) else {
            return [0.0, 0.0];
        };
        if last <= then {
            return [0.0, 0.0];
        }
        let (from, to) = (self.to_pane(space, from), self.to_pane(space, to));
        let seconds = (last - then) as f32;
        [(to[0] - from[0]) / seconds, (to[1] - from[1]) / seconds]
    }
}
