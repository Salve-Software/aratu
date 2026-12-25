//! What each layer did in the last frames, which tells what to expect of it in the next.

use std::ops::Range;

use aratu_scene::{Clip, Placement, Rect, Track};

use crate::buffers::pixels_in;
use crate::space::{Space, differs_in_size_only, growth_between};
use crate::view::View;

const SMALLEST_LARGE_PART: u64 = 16;
const SCROLL_SLACK: i32 = 2;
const SAME_POSITION: f32 = 0.05;
const SAME_OPACITY: f32 = 0.004;
const SAME_EDGE: f32 = 0.01;

#[derive(Clone, Default)]
pub(crate) struct Motion {
    pub(crate) bounds: Option<Option<Rect>>,
    area_changed: f32,
    pub(crate) place: Placement,
    before: Placement,
    ahead: Option<[Placement; 3]>,
    pub(crate) space: Space,
    pub(crate) rides: Option<u32>,
    pub(crate) leads: bool,
    pub(crate) scrolls: [bool; 2],
    pub(crate) moves: bool,
    may_scale: bool,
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

fn looks(place: &Placement) -> ([f32; 2], Option<Clip>, f32) {
    (position(place), place.clip, place.opacity)
}

fn has_same_shape(one: &Placement, other: &Placement) -> bool {
    (one.transform.matrix, one.stretch) == (other.transform.matrix, other.stretch)
}

fn is_inside(clip: Option<Clip>, of: Option<Clip>) -> bool {
    let Some(of) = of else { return true };
    let of = of.rect;
    clip.is_some_and(|Clip { rect: clip, .. }| {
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
        (self.has_moved, self.leads) = (false, false);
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
        let ahead = |track: &Track| [track.at(view.next_frame_at), track.at(view.soon), end];
        self.ahead = track.map(ahead);
        self.follow(place, is_large, view.can_scale);
        self.choose_space(&end, bounds, view);
        true
    }

    fn choose_space(&mut self, end: &Placement, bounds: Rect, view: &View<'_>) {
        let (now, size) = (&self.place, |place: &Placement| place.transform.scale());
        if self.moves && self.may_scale && !has_same_shape(now, end) {
            let larger = if size(end) > size(now) { end } else { now };
            if !self.was_seen {
                self.space = Space::default();
            }
            return self.space.make_room_for(larger, bounds, view);
        }
        if !self.was_seen {
            self.space = Space::around(end, view.scale());
        } else if !self.moves {
            self.space = Space::around(now, view.scale());
        } else if !self.may_scale || now.transform.is_identity() {
            self.space.take_size_of(now, view.scale());
        }
        if !self.has_moved && self.space.has_size_of(now) {
            self.space.move_whole_pixels_from(now, view.scale());
        }
    }

    fn is_drawn_again(&self) -> bool {
        let whole = (self.bounds.flatten()).map_or(0.0, |bounds| bounds.w * bounds.h);
        self.area_changed * 2.0 >= whole
    }

    fn follow(&mut self, place: &Placement, is_large: bool, can_scale: bool) {
        let was = std::mem::replace(&mut self.place, *place);
        self.before = if self.was_seen { was } else { *place };
        let ahead = || self.ahead.iter().flatten();
        let is_leaving = ahead().any(|later| looks(later) != looks(place));
        let has_moved = is_leaving || looks(place) != looks(&self.before);
        let is_drawn_again = self.was_seen && self.is_drawn_again();
        let lasts = is_large || self.has_moved;
        let fades_in = !self.was_seen && is_large && place.opacity < 1.0;
        let starts = is_leaving || has_moved && lasts && !is_drawn_again;
        let goes_on = self.moves && self.was_seen;
        let others = || ahead().chain([&self.before]);
        let may_scale = can_scale && (self.ahead.is_some() || self.moves);
        self.may_scale = may_scale && others().all(|other| differs_in_size_only(place, other));
        let keeps_shape = self.may_scale || others().all(|other| has_same_shape(place, other));
        self.moves = self.is_scroller() || keeps_shape && (fades_in || starts || goes_on);
        self.has_moved = has_moved;
    }

    pub(crate) fn rides_with(&self, leader: u32, lead: &Self) -> bool {
        let steps = lead.steps();
        let is_see_through = (steps.iter().flatten()).any(|place| !is_whole(place.opacity));
        let is_cut = !is_inside(self.place.clip, lead.place.clip);
        if self.is_scroller() || self.leads && self.was_seen || is_see_through || is_cut {
            return false;
        }
        let is_on_a_track = self.ahead.is_some() || lead.ahead.is_some();
        if !is_on_a_track && !self.was_seen {
            return lead.place.clip.is_some();
        }
        if (is_on_a_track || lead.was_seen) && (self.goes_somewhere() || lead.goes_somewhere()) {
            return self.moves_along(lead);
        }
        self.rides == Some(leader)
    }

    fn goes_somewhere(&self) -> bool {
        let stays = Placement::default();
        (self.steps().iter()).any(|step| !is_same_step(step, &[stays; 2]))
    }

    fn steps(&self) -> [[Placement; 2]; 3] {
        match self.ahead {
            Some(ahead) => ahead.map(|later| [self.place, later]),
            None => [[self.before, self.place], [self.place; 2], [self.place; 2]],
        }
    }

    fn moves_along(&self, lead: &Self) -> bool {
        let (own, of_lead) = (self.steps(), lead.steps());
        own.iter()
            .zip(&of_lead)
            .all(|(own, lead)| is_same_step(own, lead))
    }
}

fn is_same_step(own: &[Placement; 2], lead: &[Placement; 2]) -> bool {
    let growth =
        |[from, to]: &[Placement; 2]| growth_between(from.transform.matrix, to.transform.matrix);
    let grown = growth(lead);
    let beside = |at: usize, by: [f32; 2]| {
        let ([x, y], [lead_x, lead_y]) = (position(&own[at]), position(&lead[at]));
        [(x - lead_x) / by[0], (y - lead_y) / by[1]]
    };
    let ([old_x, old_y], [x, y]) = (beside(0, [1.0; 2]), beside(1, grown));
    let shares = [0, 1].map(|at| own[at].opacity / lead[at].opacity.max(f32::EPSILON));
    (x - old_x).abs() < SAME_POSITION
        && (y - old_y).abs() < SAME_POSITION
        && (grown == [1.0; 2] || growth(own) == grown)
        && (shares[0] - shares[1]).abs() < SAME_OPACITY
}
