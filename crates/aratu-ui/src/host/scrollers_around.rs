//! The elements that scroll around a list, for a row that is held near one of their edges.

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::nodes::NodeRef;
use super::{Host, read, with};
use crate::element_ref::ElementRef;

#[derive(Clone, Copy)]
pub(crate) struct ScrollerAround {
    pub(crate) scroller: NodeRef,
    pub(crate) axis: Axis,
    pub(crate) view: [f32; 2],
    pub(crate) has_way: [bool; 2],
    pub(crate) has_stops: bool,
}

impl Host {
    pub(super) fn runs_against_the_app(&self, pane: usize, axis: Axis) -> bool {
        let node = self.panes[pane].node.filter(|_| axis == Axis::Horizontal);
        node.is_some_and(|node| self.is_mirrored(node) != self.is_app_mirrored())
    }

    fn scrollers_around(&self, list: NodeRef) -> Vec<ScrollerAround> {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let own = self.scroller_of(list);
        let panes = std::iter::successors(own.map(|own| self.panes[own].parent), outward);
        let mut found = Vec::new();
        for index in panes.filter(|pane| *pane != 0) {
            let pane = &self.panes[index];
            let Some(node) = pane.node.filter(|_| !pane.only_clips && !pane.is_locked) else {
                continue;
            };
            let scroller = self.node_ref(node);
            let frame = self
                .window_frame(scroller)
                .map(|frame| self.in_sight(frame));
            let Some(frame) = frame.map(|frame| self.frame_for_app(frame)) else {
                continue;
            };
            found.extend(pane.ways().map(|way| {
                let axis = way.axis;
                let start = axis.component(frame.x, frame.y);
                let mut has_way = [way.can_follow(1.0), way.can_follow(-1.0)];
                if self.runs_against_the_app(index, axis) {
                    has_way.reverse();
                }
                ScrollerAround {
                    scroller,
                    axis,
                    view: [start, start + axis.component(frame.w, frame.h)],
                    has_way,
                    has_stops: way.stops.are_any(),
                }
            }));
        }
        found
    }

    fn in_sight(&self, Rect { x, y, w, h }: Rect) -> Rect {
        let [left, top] = [x.max(0.0), y.max(0.0)];
        let [right, bottom] = [(x + w).min(self.view.0), (y + h).min(self.view.1)];
        Rect::new(left, top, right - left, bottom - top)
    }
}

pub(crate) fn scrollers_around(list: ElementRef) -> Vec<ScrollerAround> {
    let list = list.target();
    list.map_or_else(Vec::new, |list| read(|host| host.scrollers_around(list)))
}

pub(crate) fn scroll_content(scroller: NodeRef, axis: Axis, by: f32) -> bool {
    with(|host| {
        let pane = host.scroller_of(scroller);
        pane.is_some_and(|pane| {
            let by = if host.runs_against_the_app(pane, axis) {
                -by
            } else {
                by
            };
            host.scroll(pane, axis, by)
        })
    })
}
