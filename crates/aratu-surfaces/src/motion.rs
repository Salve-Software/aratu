//! What each layer and scroll view did in the last frames, which tells what to expect of it in the
//! next.

use std::ops::Range;

use aratu_raster::Area;
use aratu_scene::{Clip, Placement, Rect, ScrollView};

use crate::arrangement::Leader;
use crate::scaled::ScaledByApp;
use crate::space::{Space, UNSCALED, as_large_as_both, differs_in_size_only, growth_between};
use crate::view::{Ahead, View};

const SMALLEST_LARGE_PART: u64 = 16;
const SCROLL_SLACK: i32 = 2;
const SAME_POSITION: f32 = 0.05;
const SAME_OPACITY: f32 = 0.004;
const SAME_EDGE: f32 = 0.01;

#[derive(Clone, Default)]
pub(crate) struct Motion {
    pub(crate) place: Placement,
    before: Placement,
    ahead: Ahead,
    pub(crate) bounds: Rect,
    pub(crate) space: Space,
    pub(crate) rides: Option<Leader>,
    pub(crate) leads: bool,
    pub(crate) scrolls: [bool; 2],
    pub(crate) moves: bool,
    pub(crate) is_seen: bool,
    was_seen: bool,
    may_scale: bool,
    has_moved: bool,
    pub(crate) scaled_by_app: Option<ScaledByApp>,
}

// What a layer or a scroll view has to show, in its own points.
pub(crate) struct Extent {
    pub(crate) bounds: Rect,
    pub(crate) is_in_sight: bool,
    pub(crate) is_near: bool,
    scrolls: [bool; 2],
    is_large: bool,
    is_drawn_again: bool,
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

pub(crate) fn is_past(shown: &Range<i32>, whole: &Range<i32>) -> bool {
    whole.start < shown.start - SCROLL_SLACK || whole.end > shown.end + SCROLL_SLACK
}

fn is_longer(whole: &Range<i32>, clip: &Range<i32>) -> bool {
    whole.end - whole.start > clip.end - clip.start + SCROLL_SLACK
}

impl Extent {
    pub(crate) fn of_layer(
        bounds: Rect,
        area_changed: f32,
        place: &Placement,
        view: &View<'_>,
    ) -> Self {
        let (reached, clip) = (view.reached(bounds, place), view.clip_of(place));
        let has_more = |along: fn(&Area) -> &Range<i32>| {
            let clip = clip.as_ref().map(along);
            clip.is_some_and(|clip| is_longer(along(&reached), clip))
        };
        let shown = clip.as_ref().map(|clip| reached.within(clip));
        let shown = shown.as_ref().unwrap_or(&reached);
        Self {
            bounds,
            is_in_sight: view.has_in_sight(shown),
            is_near: !reached.within(&view.near).is_empty(),
            scrolls: [has_more(|area| &area.across), has_more(|area| &area.down)],
            is_large: shown.pixels() * SMALLEST_LARGE_PART >= view.window.pixels(),
            is_drawn_again: area_changed * 2.0 >= bounds.w * bounds.h,
        }
    }

    pub(crate) fn of_scroll_view(scroll_view: ScrollView, clip: Rect, place: &Placement) -> Self {
        let ([x, y], shown) = (place.offset, place.transform.bounds_before(clip));
        let shown = shown.unwrap_or_default();
        Self {
            bounds: shown.at(shown.x - x, shown.y - y),
            is_in_sight: true,
            is_near: true,
            scrolls: scroll_view.scrolls,
            is_large: true,
            is_drawn_again: false,
        }
    }
}

impl Motion {
    pub(crate) fn begin_frame(&mut self) {
        self.was_seen = std::mem::take(&mut self.is_seen);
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

    pub(crate) fn rode_with(&self, leader: Option<Leader>) -> bool {
        self.was_seen && self.rides.is_some() && self.rides == leader
    }

    pub(crate) fn follow(
        &mut self,
        (place, ahead): (&Placement, Ahead),
        extent: &Extent,
        view: &View<'_>,
    ) {
        self.is_seen = true;
        let was_on_a_track = std::mem::replace(&mut self.ahead, ahead).is_some();
        (self.bounds, self.scrolls) = (extent.bounds, extent.scrolls);
        self.go_on(place, extent, view.can_scale);
        let is_on_a_track = was_on_a_track || ahead.is_some();
        if self.moves && self.may_scale && !is_on_a_track {
            self.note_scale(view);
        }
        let end = ahead.map_or(*place, |[.., end]| end);
        self.choose_space(&end, extent.bounds, view);
    }

    fn note_scale(&mut self, view: &View<'_>) {
        if has_same_shape(&self.place, &self.before) {
            return;
        }
        if let Some(scaled) = &mut self.scaled_by_app {
            scaled.go_on(view.now);
        } else {
            let new = ScaledByApp::new(&self.space, &self.before, self.bounds, view);
            self.scaled_by_app = Some(new);
        }
    }

    pub(crate) fn ride_in(
        &mut self,
        (space, scaled): (&Space, Option<ScaledByApp>),
        there: &Placement,
        scale: f32,
    ) {
        (self.space, self.scaled_by_app) = (space.of_member(there, scale), scaled);
    }

    pub(crate) fn shown_in_another_size(&self) -> Option<&ScaledByApp> {
        let is_scaled = self.ahead.is_none() && !self.space.has_size_of(&self.place);
        self.scaled_by_app.as_ref().filter(|_| is_scaled)
    }

    fn choose_space(&mut self, end: &Placement, bounds: Rect, view: &View<'_>) {
        let now = &self.place;
        if self.moves && self.may_scale && !has_same_shape(now, end) {
            let larger = as_large_as_both(now, end);
            if !self.was_seen {
                self.space = Space::default();
            }
            let is_drawn = self.was_seen && self.leads && self.space.has_room_for(&larger);
            if !is_drawn {
                self.space.make_room_for(&larger, bounds, view);
            }
            return;
        }
        let scaled = self.shown_in_another_size();
        let is_still = scaled.is_some_and(|scaled| scaled.is_still(view.now));
        if !self.was_seen {
            self.space = Space::around(end, view.scale());
        } else if !self.moves || is_still {
            self.space = Space::around(now, view.scale());
        } else if !self.may_scale || now.transform.is_identity() {
            self.space.take_size_of(now, view.scale());
        } else if let Some(scaled) = &mut self.scaled_by_app {
            let step = [&self.before, now];
            self.space = scaled.space_for(self.space, (step, bounds), view);
        }
        if !self.moves || now.transform.is_identity() || is_still {
            self.scaled_by_app = None;
        }
        if !self.has_moved && self.space.has_size_of(now) {
            self.space.move_whole_pixels_from(now, view.scale());
        }
    }

    fn go_on(&mut self, place: &Placement, extent: &Extent, can_scale: bool) {
        let was = std::mem::replace(&mut self.place, *place);
        self.before = if self.was_seen { was } else { *place };
        let ahead = || self.ahead.iter().flatten();
        let is_leaving = ahead().any(|later| looks(later) != looks(place));
        let has_moved = is_leaving || looks(place) != looks(&self.before);
        let is_drawn_again = self.was_seen && extent.is_drawn_again;
        let lasts = extent.is_large || self.has_moved;
        let fades_in = !self.was_seen && extent.is_large && place.opacity < 1.0;
        let starts = is_leaving || has_moved && lasts && !is_drawn_again;
        let goes_on = self.moves && self.was_seen;
        let others = || ahead().chain([&self.before]);
        self.may_scale = can_scale && others().all(|other| differs_in_size_only(place, other));
        let keeps_shape = self.may_scale || others().all(|other| has_same_shape(place, other));
        self.moves = self.is_scroller() || keeps_shape && (fades_in || starts || goes_on);
        self.has_moved = has_moved;
    }

    // What is in a scroll view goes with it, unless it is seen to move on its own. A lead that is gone
    // later, as a page that another one covers, is not see-through then: what is gone needs no group.
    pub(crate) fn rides_with(&self, leader: Leader, lead: &Self, is_in_it: bool) -> bool {
        let later = lead.ahead.iter().flatten();
        let later = later.filter(|place| place.opacity > 0.0);
        let mut places = later.chain([&lead.place]);
        let is_see_through = places.any(|place| !is_whole(place.opacity));
        let is_out = !is_inside(self.place.clip, lead.place.clip);
        let is_beside = !is_in_it && (self.is_scroller() || matches!(leader, Leader::Scroll(_)));
        if is_see_through || is_out || is_beside {
            return false;
        }
        let is_same_place = (&self.place, &self.ahead) == (&lead.place, &lead.ahead);
        if is_same_place && (is_in_it || !self.was_seen) {
            return true;
        }
        if self.leads && self.was_seen {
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
        match &self.ahead {
            Some(ahead) => ahead.iter().any(|later| is_a_step([&self.place, later])),
            None => is_a_step([&self.before, &self.place]),
        }
    }

    fn step(&self, at: usize) -> [&Placement; 2] {
        match &self.ahead {
            Some(ahead) => [&self.place, &ahead[at]],
            None if at == 0 => [&self.before, &self.place],
            None => [&self.place; 2],
        }
    }

    fn moves_along(&self, lead: &Self) -> bool {
        let is_on_a_track = self.ahead.is_some() || lead.ahead.is_some();
        let steps = if is_on_a_track { 3 } else { 1 };
        (0..steps).all(|at| is_same_step(self.step(at), lead.step(at)))
    }
}

fn is_a_step([from, to]: [&Placement; 2]) -> bool {
    let ([old_x, old_y], [x, y]) = (position(from), position(to));
    (x - old_x).abs() >= SAME_POSITION
        || (y - old_y).abs() >= SAME_POSITION
        || (from.opacity - to.opacity).abs() >= SAME_OPACITY
}

fn is_same_step(own: [&Placement; 2], lead: [&Placement; 2]) -> bool {
    let growth =
        |[from, to]: [&Placement; 2]| growth_between(from.transform.matrix, to.transform.matrix);
    let grown = growth(lead);
    let beside = |at: usize, by: [f32; 2]| {
        let ([x, y], [lead_x, lead_y]) = (position(own[at]), position(lead[at]));
        [(x - lead_x) / by[0], (y - lead_y) / by[1]]
    };
    let ([old_x, old_y], [x, y]) = (beside(0, UNSCALED), beside(1, grown));
    let shares = [0, 1].map(|at| own[at].opacity / lead[at].opacity.max(f32::EPSILON));
    let go_together = own[1].opacity == 0.0 && lead[1].opacity == 0.0;
    (x - old_x).abs() < SAME_POSITION
        && (y - old_y).abs() < SAME_POSITION
        && (grown == UNSCALED || growth(own) == grown)
        && (go_together || (shares[0] - shares[1]).abs() < SAME_OPACITY)
}
