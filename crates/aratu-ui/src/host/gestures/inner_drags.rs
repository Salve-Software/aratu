//! Drags of a scroll element that the elements around it take a part of.

use std::rc::Rc;

use aratu_layout::Axis;

use super::handlers::call;
use crate::host::nodes::NodeRef;
use crate::host::{Host, with};

/// A drag of a vertical scroll element, as an element around it is offered it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InnerDrag {
    /// How far the content is to go, in points, before it does. Up is positive.
    Before(f32),
    /// The part of that for which the content has no way left.
    Left(f32),
    /// The finger went, at this speed in points per second.
    Released(f32),
}

pub(crate) type InnerDragHandler = Box<dyn FnMut(InnerDrag) -> f32>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SharedDrag {
    pub(crate) scroller: NodeRef,
    pub(crate) takers: Rc<[NodeRef]>,
    pub(crate) step: SharedStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SharedStep {
    Moved(f32),
    Released { speed: f32, now: f64 },
}

impl Host {
    // From the innermost outward.
    pub(super) fn takers_around(&self, pane: usize) -> Option<Rc<[NodeRef]>> {
        let takers = &self.handlers.inner_drags;
        if takers.is_empty() || self.panes[pane].way.axis != Axis::Vertical {
            return None;
        }
        let mut found = Vec::new();
        for node in self.ancestors(self.panes[pane].node) {
            if takers.contains_key(&node) && Some(node) != self.panes[pane].node {
                found.push(self.node_ref(node));
            }
            if self.handlers.drag_containers.contains(&node) {
                break;
            }
        }
        (!found.is_empty()).then(|| found.into())
    }

    fn scroll_shared(&mut self, scroller: NodeRef, by: f32) -> f32 {
        let Some(pane) = self.scroller_of(scroller) else {
            return 0.0;
        };
        let way = &self.panes[pane].way;
        let axis = way.axis;
        if way.overscroll() != 0.0 {
            self.drag_by(pane, axis, by);
            return 0.0;
        }
        let before = way.scrolled;
        self.scroll(pane, axis, by);
        by - (self.panes[pane].way.scrolled - before) as f32
    }

    fn pull_shared(&mut self, scroller: NodeRef, by: f32) {
        if let Some(pane) = self.scroller_of(scroller).filter(|_| by != 0.0) {
            let by = self.pull_by(pane, by);
            self.drag_by(pane, self.panes[pane].way.axis, by);
        }
    }

    fn release_shared(&mut self, scroller: NodeRef, speed: f32, now: f64) {
        if let Some(pane) = self.scroller_of(scroller) {
            let axis = self.panes[pane].way.axis;
            self.release_at(pane, axis, [speed, speed.abs()], now);
        }
    }
}

fn offer<'a>(
    takers: impl Iterator<Item = &'a NodeRef>,
    part: fn(f32) -> InnerDrag,
    whole: f32,
) -> f32 {
    takers.fold(whole, |mut left, taker| {
        call(
            *taker,
            |host| &mut host.handlers.inner_drags,
            |take| left -= take(part(left)),
        );
        left
    })
}

pub(super) fn share(drag: &SharedDrag) {
    let SharedDrag {
        scroller, takers, ..
    } = drag;
    match drag.step {
        SharedStep::Moved(by) => {
            let by = offer(takers.iter().rev(), InnerDrag::Before, by);
            let left = with(|host| host.scroll_shared(*scroller, by));
            let left = offer(takers.iter(), InnerDrag::Left, left);
            with(|host| host.pull_shared(*scroller, left));
        }
        SharedStep::Released { speed, now } => {
            let speed = offer(takers.iter().rev(), InnerDrag::Released, speed);
            with(|host| host.release_shared(*scroller, speed, now));
        }
    }
}
