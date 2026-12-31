//! How far a finger has to scroll for an element to be in sight, where it can, and what is over the
//! element there. Only tests ask.

use aratu_layout::Axis;
use aratu_scene::{Rect, Scene};

use super::gestures::drags::DragTarget;
use super::links::part_from_id;
use super::mirror::{mirrored_in, turned};
use super::nodes::NodeRef;
use super::panes::Pane;
use super::way::Way;
use super::{Host, read};

const LEAST_DISTANCE: f32 = 0.5;
const PART_THAT_TURNS_A_PAGE: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WayToShow {
    pub(crate) scroller: NodeRef,
    pub(crate) by: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollArea {
    pub(crate) open: Rect,
    pub(crate) scrolled: [f64; 2],
    pub(crate) is_locked: bool,
}

fn after_scrolling(part: Rect, way: &Way, scrolled: f64) -> Rect {
    let gone = (scrolled - way.base) as f32;
    match way.axis {
        Axis::Horizontal => part.at(part.x - gone, part.y),
        Axis::Vertical => part.at(part.x, part.y - gone),
    }
}

impl Pane {
    fn without_insets(&self, view: Rect) -> Rect {
        self.ways().fold(view, |Rect { x, y, w, h }, way| {
            let [before, after] = way.content_insets;
            match way.axis {
                Axis::Horizontal => Rect::new(x + before, y, w - before - after, h),
                Axis::Vertical => Rect::new(x, y + before, w, h - before - after),
            }
        })
    }
}

impl Host {
    // Of the outermost element that has to scroll, for the others may be out of sight in it.
    fn way_to_show(&self, target: NodeRef) -> Option<WayToShow> {
        if !self.is_there(target) {
            return None;
        }
        let mut part = self.nodes.frames[target.node];
        let mut index = self.pane_of(target.node);
        let mut outermost = None;
        while index != 0 {
            let pane = &self.panes[index];
            if let Some(node) = pane.node {
                let (view, covered) = (self.nodes.frames[node], self.keyboard_top_in(pane.parent));
                let mut by = [0.0; 2];
                let is_mirrored = self.is_mirrored(node);
                if is_mirrored {
                    part = mirrored_in(view, part);
                }
                for way in pane.ways() {
                    let place = way.place_that_shows(part, view, covered, false);
                    part = after_scrolling(part, way, place);
                    by[way.axis as usize] = self.whole_page(index, way, place - way.scrolled);
                }
                if is_mirrored {
                    part = mirrored_in(view, part);
                    by = turned(by);
                }
                if by.iter().any(|by| by.abs() >= LEAST_DISTANCE) {
                    let scroller = self.node_ref(node);
                    outermost = Some(WayToShow { scroller, by });
                }
            } else {
                let [across, down] = pane.shift();
                let across = self.turned_along(index, Axis::Horizontal, across);
                part = part.at(part.x + across, part.y + down);
            }
            index = pane.parent;
        }
        outermost
    }

    fn whole_page(&self, pane: usize, way: &Way, by: f64) -> f32 {
        let by = by as f32;
        let view = self.viewport_along(pane, way.axis);
        match way.stops.step_in(view) {
            Some(step) if by.abs() >= LEAST_DISTANCE => {
                by.signum() * by.abs().max(step * PART_THAT_TURNS_A_PAGE)
            }
            _ => by,
        }
    }

    fn scroll_area(&self, scroller: NodeRef) -> Option<ScrollArea> {
        let pane = &self.panes[self.scroller_of(scroller)?];
        let (width, height, _) = self.view;
        let window = Rect::new(0.0, 0.0, width, height - self.fields.keyboard_height);
        let whole = pane.place.clip_rect()?;
        let mut open = pane.without_insets(whole);
        if self.is_mirrored(scroller.node) {
            open = mirrored_in(whole, open);
        }
        let mut scrolled = [0.0; 2];
        for way in pane.ways() {
            scrolled[way.axis as usize] = way.scrolled;
        }
        Some(ScrollArea {
            open: open.intersection(window)?,
            scrolled,
            is_locked: pane.is_locked,
        })
    }
}

// Whether a finger that goes down there moves this content, and not a map in it or what is over it.
pub(crate) fn would_drag(scene: &Scene, scroller: NodeRef, [x, y]: [f32; 2], by: [f32; 2]) -> bool {
    read(|host| {
        let hit = host.node_at(scene, x, y);
        let travel = by.map(|by| -by);
        let target = host.target_of_travel(hit, host.pane_around(hit), travel);
        let own = host.scroller_of(scroller).map(DragTarget::Pane);
        host.who_takes_touch(hit).is_none() && target.is_some() && target == own
    })
}

pub(crate) fn line_of_cover(scene: &Scene, element: u64, [x, y]: [f32; 2]) -> Option<String> {
    let target = part_from_id(element).0.node;
    read(|host| {
        let found_by_finger = host.node_at(scene, x, y)?;
        let is_inside = host.is_within(found_by_finger, target);
        let is_around = host.is_within(target, found_by_finger);
        let is_cover = !is_inside && !is_around;
        is_cover.then(|| host.nodes.sources[found_by_finger].to_string())
    })
}

pub(crate) fn way_to_show(element: u64) -> Option<WayToShow> {
    read(|host| host.way_to_show(part_from_id(element).0))
}

pub(crate) fn way_on(scroller: NodeRef, by: [f32; 2]) -> WayToShow {
    let by = read(|host| host.turned_in(scroller.node, by));
    WayToShow { scroller, by }
}

pub(crate) fn scroll_area(scroller: NodeRef) -> Option<ScrollArea> {
    read(|host| host.scroll_area(scroller))
}

pub(crate) fn scroller_with_id(element: u64) -> NodeRef {
    part_from_id(element).0
}
