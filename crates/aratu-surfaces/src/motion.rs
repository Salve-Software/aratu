//! What each layer did in the last frames, which tells what to expect of it in the next.

use std::ops::Range;

use aratu_scene::{Placement, Rect, Track};

use crate::tiles::pixels_in;
use crate::view::View;

const SMALLEST_LARGE_PART: u64 = 16;
const SCROLL_SLACK: i32 = 2;
const SAME_POSITION: f32 = 0.05;
const SAME_OPACITY: f32 = 0.004;
const SAME_EDGE: f32 = 0.01;

// A group moves by whole pixels from `drawn_at`, the position in pixels that its content was drawn
// for: where the layer rests, or where its track ends, so that nothing is drawn again there.
#[derive(Clone, Default)]
pub(crate) struct Motion {
    pub(crate) bounds: Option<Option<Rect>>,
    area_changed: f32,
    pub(crate) place: Placement,
    before: Placement,
    next: Option<Placement>,
    pub(crate) drawn_at: [f32; 2],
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

pub(crate) fn is_same_edge(one: f32, other: f32) -> bool {
    (one - other).abs() < SAME_EDGE
}

pub(crate) fn is_whole(share: f32) -> bool {
    (share - 1.0).abs() < SAME_OPACITY
}

fn looks(place: &Placement) -> ([f32; 2], Option<Rect>, f32) {
    (position(place), place.clip, place.opacity)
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

fn is_past(shown: &Range<i32>, whole: &Range<i32>) -> bool {
    whole.start < shown.start - SCROLL_SLACK || whole.end > shown.end + SCROLL_SLACK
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

    // A layer that comes to rest in sight counts from the start of its track, so that it is drawn
    // together with what it moves along with.
    pub(crate) fn is_seen(
        &mut self,
        view: &View<'_>,
        (index, place): (u32, &Placement),
        leader: Option<u32>,
    ) -> bool {
        let bounds = *(self.bounds).get_or_insert_with(|| view.raster.bounds(index));
        let Some(bounds) = bounds else { return false };
        let track = view.raster.scene().layer(index).track.as_ref();
        let end = track.map_or(*place, Track::last);
        let shown = view.shown(bounds, place);
        let goes_on_riding = self.was_seen && self.rides.is_some() && self.rides == leader;
        let is_in_sight = goes_on_riding
            || view.has_in_sight(&shown)
            || view.has_in_sight(&view.shown(bounds, &end));
        if !is_in_sight {
            return false;
        }
        self.is_seen = true;
        let reached = view.reached(bounds, place);
        self.scrolls = [
            is_past(&shown.across, &reached.across),
            is_past(&shown.down, &reached.down),
        ];
        let is_large = pixels_in(&shown) * SMALLEST_LARGE_PART >= pixels_in(&view.window);
        self.next = track.map(|track| track.at(view.next_frame_at));
        self.follow(place, is_large);
        self.anchor(&end, view.scale());
        true
    }

    fn anchor(&mut self, end: &Placement, scale: f32) {
        let [at, end] = [&self.place, end].map(|place| position(place).map(|side| side * scale));
        if !self.was_seen {
            self.drawn_at = end;
        } else if !self.moves {
            self.drawn_at = at;
        } else if !self.has_moved {
            let moved = [0, 1].map(|axis| (at[axis] - self.drawn_at[axis]).round());
            self.drawn_at = [at[0] - moved[0], at[1] - moved[1]];
        }
    }

    fn is_drawn_again(&self) -> bool {
        let whole = (self.bounds.flatten()).map_or(0.0, |bounds| bounds.w * bounds.h);
        self.area_changed * 2.0 >= whole
    }

    fn follow(&mut self, place: &Placement, is_large: bool) {
        let was = std::mem::replace(&mut self.place, *place);
        self.before = if self.was_seen { was } else { *place };
        let is_leaving = (self.next).is_some_and(|next| looks(&next) != looks(place));
        let has_moved = is_leaving || looks(place) != looks(&self.before);
        let is_drawn_again = self.was_seen && self.is_drawn_again();
        let lasts = is_large || is_leaving || self.has_moved;
        let fades_in = !self.was_seen && is_large && place.opacity < 1.0;
        let starts = has_moved && lasts && !is_drawn_again;
        let goes_on = self.moves && self.was_seen;
        let mut others = [Some(self.before), self.next].into_iter().flatten();
        let keeps_shape = others.all(|other| has_same_shape(place, &other));
        self.moves = self.is_scroller() || keeps_shape && (fades_in || starts || goes_on);
        self.has_moved = has_moved;
    }

    pub(crate) fn rides_with(&self, leader: u32, lead: &Self) -> bool {
        let is_see_through = (lead.expected_step().iter()).any(|place| !is_whole(place.opacity));
        let is_cut = !is_inside(self.place.clip, lead.place.clip);
        if self.is_scroller() || is_see_through || is_cut {
            return false;
        }
        if self.next.is_some() || lead.next.is_some() {
            return self.moves_along(lead);
        }
        if !self.was_seen {
            return lead.place.clip.is_some();
        }
        if lead.was_seen && (self.has_moved || lead.has_moved) {
            return self.moves_along(lead);
        }
        self.rides == Some(leader)
    }

    fn expected_step(&self) -> [Placement; 2] {
        let last = [self.before, self.place];
        self.next.map_or(last, |next| [self.place, next])
    }

    fn moves_along(&self, lead: &Self) -> bool {
        let (own, of_lead) = (self.expected_step(), lead.expected_step());
        let moved = |[from, to]: &[Placement; 2]| {
            let ([old_x, old_y], [x, y]) = (position(from), position(to));
            [x - old_x, y - old_y]
        };
        let ([x, y], [lead_x, lead_y]) = (moved(&own), moved(&of_lead));
        let shares = [0, 1].map(|at| own[at].opacity / of_lead[at].opacity.max(f32::EPSILON));
        (x - lead_x).abs() < SAME_POSITION
            && (y - lead_y).abs() < SAME_POSITION
            && (shares[0] - shares[1]).abs() < SAME_OPACITY
    }
}
