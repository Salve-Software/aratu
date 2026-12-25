//! What an app scales in each frame, as a page that goes with a finger. Its end is not known, so the
//! compositor shows it larger or smaller than it was drawn, until that is too much or the app stops
//! (ADR-0078).

use std::time::{Duration, Instant};

use aratu_raster::Area;
use aratu_scene::{Placement, Rect};

use crate::motion::is_past;
use crate::space::Space;
use crate::view::{View, pixels_of};

const STILL_AFTER: Duration = Duration::from_millis(100);
// The app writes its texts for the new size 120 ms after it stops, and one frame draws both.
const SHARPEN_AFTER: Duration = Duration::from_millis(140);
const NEARLY_THE_SAME: f32 = 1.03;
const MOST_ENLARGED: f32 = 1.15;
const SMALLEST_SHARE: f32 = 0.5;

#[derive(Clone)]
pub(crate) struct ScaledByApp {
    last_at: Instant,
    has_gone_on: bool,
    drawn: Area,
}

fn content_in(space: &Space, place: &Placement, bounds: Rect, view: &View<'_>) -> Area {
    view.reached(bounds, &space.place_beside(place, place, view.scale()))
}

fn in_sight(space: &Space, place: &Placement, bounds: Rect, view: &View<'_>) -> Area {
    let clip = place.clip_rect();
    let clip = clip.map(|clip| pixels_of(clip, view.scale()).within(&view.window));
    let seen = clip.as_ref().unwrap_or(&view.window);
    let seen = space.fit(place, bounds, view).before(seen);
    content_in(space, place, bounds, view).within(&seen)
}

fn is_between(least: f32, growth: [f32; 2], most: f32) -> bool {
    growth.into_iter().all(|by| (least..=most).contains(&by))
}

impl ScaledByApp {
    pub(crate) fn new(space: &Space, before: &Placement, bounds: Rect, view: &View<'_>) -> Self {
        Self {
            last_at: view.now,
            has_gone_on: false,
            drawn: in_sight(space, before, bounds, view),
        }
    }

    pub(crate) fn go_on(&mut self, now: Instant) {
        (self.last_at, self.has_gone_on) = (now, true);
    }

    pub(crate) fn is_still(&self, now: Instant) -> bool {
        now >= self.last_at + STILL_AFTER
    }

    pub(crate) fn sharpens_at(&self) -> Instant {
        self.last_at + SHARPEN_AFTER
    }

    pub(crate) fn space_for(
        &mut self,
        space: Space,
        ([before, now], bounds): ([&Placement; 2], Rect),
        view: &View<'_>,
    ) -> Space {
        let growth = space.growth(now);
        let is_as_before = is_between(1.0 / NEARLY_THE_SAME, growth, NEARLY_THE_SAME);
        let has_jumped = !self.has_gone_on && !is_as_before;
        let enlarged = if !has_jumped && self.shows_more(&space, ([before, now], bounds), view) {
            MOST_ENLARGED
        } else if has_jumped || !is_between(SMALLEST_SHARE, growth, MOST_ENLARGED) {
            1.0
        } else {
            return space;
        };
        let space = Space::with_room_around(now, enlarged, view);
        self.drawn = content_in(&space, now, bounds, view).within(&view.window);
        space
    }

    fn shows_more(
        &self,
        space: &Space,
        ([before, now], bounds): ([&Placement; 2], Rect),
        view: &View<'_>,
    ) -> bool {
        if now.transform.scale() >= before.transform.scale() {
            return false;
        }
        let (sight, drawn) = (in_sight(space, now, bounds, view), &self.drawn);
        is_past(&drawn.across, &sight.across) || is_past(&drawn.down, &sight.down)
    }
}
