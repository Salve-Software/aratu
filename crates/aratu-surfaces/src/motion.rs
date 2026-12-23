//! What each layer did in the last frames, which tells what to expect of it in the next.

use std::ops::Range;

use aratu_raster::{Area, Raster};
use aratu_scene::{Placement, Rect};

// A layer that covers this part of the window moves by itself since its first step, and a smaller
// one since the second: until then it is cheaper to draw it again.
const SMALLEST_LARGE_PART: u64 = 16;
const SCROLL_SLACK: i32 = 2;
const SAME_POSITION: f32 = 0.05;
const SAME_OPACITY: f32 = 0.004;
const SAME_EDGE: f32 = 0.01;

// A group moves by whole pixels, so `drawn_fraction`, the part of a pixel its content was drawn at,
// is kept while the layer moves.
#[derive(Clone, Default)]
pub(crate) struct Motion {
    bounds: Option<Option<Rect>>,
    area_changed: f32,
    pub(crate) place: Placement,
    before: Placement,
    pub(crate) drawn_fraction: [f32; 2],
    pub(crate) rides: Option<u32>,
    pub(crate) scrolls: [bool; 2],
    pub(crate) moves: bool,
    has_moved: bool,
    is_seen: bool,
    was_seen: bool,
}

pub(crate) fn position(place: &Placement) -> [f32; 2] {
    place.transform.apply(place.offset)
}

pub(crate) fn pixels_of(clip: Rect, scale: f32) -> Area {
    let edge = |side: f32| (side * scale).round() as i32;
    Area {
        across: edge(clip.x)..edge(clip.x + clip.w),
        down: edge(clip.y)..edge(clip.y + clip.h),
    }
}

pub(crate) fn is_same_edge(one: f32, other: f32) -> bool {
    (one - other).abs() < SAME_EDGE
}

pub(crate) fn is_whole(share: f32) -> bool {
    (share - 1.0).abs() < SAME_OPACITY
}

fn has_same_shape(one: &Placement, other: &Placement) -> bool {
    (one.transform.matrix, one.stretch) == (other.transform.matrix, other.stretch)
}

fn is_inside(clip: Option<Rect>, of: Option<Rect>) -> bool {
    let Some(of) = of else { return true };
    clip.is_some_and(|clip| {
        clip.x >= of.x - SAME_EDGE
            && clip.y >= of.y - SAME_EDGE
            && clip.x + clip.w <= of.x + of.w + SAME_EDGE
            && clip.y + clip.h <= of.y + of.h + SAME_EDGE
    })
}

fn pixels_in(area: &Area) -> u64 {
    let [width, height] = area.size().map(u64::from);
    width * height
}

impl Motion {
    pub(crate) fn begin_frame(&mut self) {
        self.was_seen = std::mem::take(&mut self.is_seen);
        self.area_changed = 0.0;
    }

    pub(crate) fn content_changed(&mut self, area: f32) {
        self.bounds = None;
        self.area_changed += area;
    }

    pub(crate) fn is_scroller(&self) -> bool {
        self.scrolls != [false; 2]
    }

    pub(crate) fn may_settle(&self) -> bool {
        self.is_seen && self.moves && !self.is_scroller()
    }

    pub(crate) fn settle(&mut self) {
        self.moves = self.is_scroller();
        self.has_moved = false;
    }

    pub(crate) fn is_seen_at(
        &mut self,
        raster: &Raster,
        (index, place): (u32, &Placement),
        scale: f32,
        window: &Area,
    ) -> bool {
        let bounds = *(self.bounds).get_or_insert_with(|| raster.bounds(index));
        let Some(bounds) = bounds else { return false };
        let reached = raster.area_reached(bounds, place);
        let clip = place.clip.map(|clip| pixels_of(clip, scale));
        let shown = (clip.as_ref()).map_or(reached.clone(), |clip| reached.within(clip));
        if shown.within(window).is_empty() {
            return false;
        }
        self.is_seen = true;
        let is_past = |shown: &Range<i32>, whole: &Range<i32>| {
            let slack = SCROLL_SLACK;
            whole.start < shown.start - slack || whole.end > shown.end + slack
        };
        self.scrolls = [
            is_past(&shown.across, &reached.across),
            is_past(&shown.down, &reached.down),
        ];
        let is_large = pixels_in(&shown) * SMALLEST_LARGE_PART >= pixels_in(window);
        self.follow(place, scale, is_large);
        true
    }

    fn is_drawn_again(&self) -> bool {
        let whole = (self.bounds.flatten()).map_or(0.0, |bounds| bounds.w * bounds.h);
        self.area_changed * 2.0 >= whole
    }

    fn follow(&mut self, place: &Placement, scale: f32, is_large: bool) {
        let was = std::mem::replace(&mut self.place, *place);
        self.before = if self.was_seen { was } else { *place };
        let looks = |place: &Placement| (position(place), place.clip, place.opacity);
        let has_moved = looks(place) != looks(&self.before);
        if !has_moved {
            let pixels = position(place).map(|side| side * scale);
            self.drawn_fraction = pixels.map(|side| side - side.round());
        }
        let fades_in = !self.was_seen && is_large && place.opacity < 1.0;
        let starts = has_moved && (is_large || self.has_moved) && !self.is_drawn_again();
        let goes_on = self.moves && self.was_seen;
        let keeps_shape = has_same_shape(place, &self.before);
        self.moves = self.is_scroller() || keeps_shape && (fades_in || starts || goes_on);
        self.has_moved = has_moved;
    }

    pub(crate) fn rides_with(&self, leader: u32, lead: &Self) -> bool {
        let is_brighter = self.place.opacity > lead.place.opacity + SAME_OPACITY;
        let is_cut = !is_inside(self.place.clip, lead.place.clip);
        if self.is_scroller() || is_brighter || is_cut {
            return false;
        }
        if !self.was_seen {
            return lead.place.clip.is_some();
        }
        if lead.was_seen && (self.has_moved || lead.has_moved) {
            return self.moved_along(lead);
        }
        self.rides == Some(leader)
    }

    fn moved_along(&self, lead: &Self) -> bool {
        let step = |motion: &Self| {
            let ([x, y], [old_x, old_y]) = (position(&motion.place), position(&motion.before));
            [x - old_x, y - old_y]
        };
        let ([x, y], [lead_x, lead_y]) = (step(self), step(lead));
        let share =
            |own: &Placement, lead: &Placement| own.opacity / lead.opacity.max(f32::EPSILON);
        let shares = [
            share(&self.place, &lead.place),
            share(&self.before, &lead.before),
        ];
        (x - lead_x).abs() < SAME_POSITION
            && (y - lead_y).abs() < SAME_POSITION
            && (shares[0] - shares[1]).abs() < SAME_OPACITY
    }
}
