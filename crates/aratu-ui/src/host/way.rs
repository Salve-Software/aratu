//! A way that the content of a pane goes, along an axis: how far it went, how far it may, and what
//! moves it.

use aratu_layout::Axis;
use aratu_reactive::{Effect, Signal};
use aratu_scene::LayerId;

use super::elastic::Elastic;
use super::indicator::Indicator;
use super::momentum::Momentum;
use super::panes::Pane;
use super::stops::Stops;
use super::travel::Travel;

const FARTHEST: f64 = 1e12;
const LONGEST_GLIDE: f64 = 2.0;
const NEARLY_A_PAGE: f64 = 1e-3;
const SAME_LENGTH: f64 = 0.5;
pub(super) const BOTH_AXES: [Axis; 2] = [Axis::Horizontal, Axis::Vertical];

pub(super) struct Way {
    pub(super) axis: Axis,
    pub(super) scrolled: f64,
    pub(super) sought: Option<f64>,
    pub(super) base: f64,
    pub(super) travel: Travel,
    pub(super) end_of_content: Option<f32>,
    pub(super) content_insets: [f32; 2],
    pub(super) stops: Stops,
    step: Option<f32>,
    pub(super) elastic: Option<Elastic>,
    pub(super) momentum: Momentum,
    pub(super) released_at: Option<f64>,
    pub(super) position: Option<Signal<f64>>,
    pub(super) position_effect: Option<Effect>,
    pub(super) published_offset: f64,
    pub(super) indicator: Option<Indicator>,
}

impl Pane {
    pub(super) fn ways(&self) -> impl Iterator<Item = &Way> {
        std::iter::once(&self.way).chain(self.across.as_deref())
    }

    pub(super) fn ways_mut(&mut self) -> impl Iterator<Item = &mut Way> {
        std::iter::once(&mut self.way).chain(self.across.as_deref_mut())
    }

    pub(super) fn keep_within_ends(&mut self) {
        self.way.keep_within_ends(self.pull.is_some());
        if let Some(across) = &mut self.across {
            across.keep_within_ends(false);
        }
    }

    pub(super) fn way_along(&self, axis: Axis) -> Option<&Way> {
        if self.way.axis == axis {
            Some(&self.way)
        } else {
            self.across.as_deref()
        }
    }

    pub(super) fn way_along_mut(&mut self, axis: Axis) -> Option<&mut Way> {
        if self.way.axis == axis {
            Some(&mut self.way)
        } else {
            self.across.as_deref_mut()
        }
    }

    pub(super) fn scrolls(&self) -> [bool; 2] {
        if self.node.is_none() || self.only_clips {
            return [false; 2];
        }
        let moves = |axis| (self.way_along(axis)).is_some_and(|way| way.travel.is_any());
        BOTH_AXES.map(moves)
    }

    pub(super) fn may_go_down(&self) -> bool {
        let is_scroller = self.node.is_some() && !self.only_clips;
        is_scroller && self.way_along(Axis::Vertical).is_some()
    }

    pub(super) fn is_past_an_end(&self) -> bool {
        self.ways().any(|way| way.overscroll() != 0.0)
    }

    pub(super) fn has_thumb(&self, layer: LayerId) -> bool {
        let mut thumbs = self.ways().filter_map(|way| way.indicator.as_ref());
        thumbs.any(|thumb| thumb.layer == layer)
    }

    pub(super) fn shift_of_content(&self) -> [f64; 2] {
        let mut shift = [0.0; 2];
        shift[self.way.axis as usize] = self.way.scrolled - self.way.base + self.overscroll();
        if let Some(across) = &self.across {
            shift[across.axis as usize] = across.scrolled + across.overscroll();
        }
        shift
    }
}

impl Way {
    pub(super) fn new(axis: Axis) -> Self {
        Self {
            axis,
            scrolled: 0.0,
            sought: None,
            base: 0.0,
            travel: Travel::default(),
            end_of_content: None,
            content_insets: [0.0, 0.0],
            stops: Stops::Anywhere,
            step: None,
            elastic: None,
            momentum: Momentum::default(),
            released_at: None,
            position: None,
            position_effect: None,
            published_offset: 0.0,
            indicator: None,
        }
    }

    pub(super) fn renew_elastic(&mut self, is_elastic: bool) {
        if is_elastic {
            self.elastic.get_or_insert_default();
        } else {
            self.elastic = None;
        }
    }

    pub(super) fn overscroll(&self) -> f64 {
        self.elastic.as_ref().map_or(0.0, Elastic::offset)
    }

    pub(super) fn has_inertia(&self, is_dragged: impl Fn() -> bool) -> bool {
        self.momentum.is_moving() || (self.overscroll() != 0.0 && !is_dragged())
    }

    pub(super) fn is_at_rest(&self) -> bool {
        self.released_at.is_none() && !self.momentum.is_moving() && self.overscroll() == 0.0
    }

    pub(super) fn can_follow(&self, finger: f32) -> bool {
        if finger > 0.0 {
            self.scrolled > self.travel.least
        } else {
            self.scrolled < self.travel.most
        }
    }

    // Returns how far the content goes along with its start, if it was there.
    pub(super) fn set_insets(&mut self, insets: [f32; 2]) -> f64 {
        let was_at_start = self.scrolled <= self.travel.least;
        let least = -f64::from(insets[0]);
        self.content_insets = insets;
        self.travel = Travel {
            least,
            most: self.travel.most.max(least),
        };
        if was_at_start {
            least - self.scrolled
        } else {
            0.0
        }
    }

    pub(super) fn go_on_in(&mut self, travel: Travel, view: f32) -> f64 {
        let before = std::mem::replace(&mut self.travel, travel);
        let now = self.stops.step_in(view);
        let was = std::mem::replace(&mut self.step, now);
        let Some((was, now)) = was.zip(now).filter(|(was, now)| was != now) else {
            return 0.0;
        };
        let [was, now] = [was, now].map(f64::from);
        let gone = self.scrolled - before.least;
        let grown = travel.length() + now - before.length() - was;
        let place = if self.stops.are_pages() && grown.abs() < SAME_LENGTH {
            (gone / now + NEARLY_A_PAGE).floor()
        } else {
            gone / was
        };
        let place = if self.momentum.stop() {
            place.round()
        } else {
            place
        };
        let same_place = travel.clamp(travel.least + place * now);
        same_place - self.scrolled
    }

    pub(super) fn next_stop(&self, speed: f32, view: f32) -> Option<f64> {
        let step = self.stops.step_in(view)?;
        let (start, long) = (self.travel.least, f64::from(step));
        let next = self
            .stops
            .after((self.scrolled - start) / long, speed, step);
        Some(self.travel.clamp(start + next * long))
    }

    // It goes whole steps, if it has stops, and one at least.
    pub(super) fn after(&self, by: f64, view: f32) -> f64 {
        let Some(step) = self.stops.step_in(view) else {
            return self.scrolled + by;
        };
        let step = f64::from(step);
        let at = (self.scrolled - self.travel.least) / step;
        let steps = (by.abs() / step).floor().max(1.0);
        let next = if by > 0.0 {
            (at + NEARLY_A_PAGE).floor() + steps
        } else {
            (at - NEARLY_A_PAGE).ceil() - steps
        };
        self.travel.least + next * step
    }

    pub(super) fn stop(&mut self) {
        self.momentum.stop();
        if let Some(elastic) = &mut self.elastic {
            elastic.reset();
        }
    }

    // Returns whether it moved, as those after it do.
    pub(super) fn go(&mut self, by: f32) -> bool {
        let scrolled = self.travel.clamp(self.scrolled + f64::from(by));
        let was_pulled = self.elastic.as_mut().is_some_and(Elastic::reset);
        let before = std::mem::replace(&mut self.scrolled, scrolled);
        was_pulled || scrolled != before
    }

    pub(super) fn drag(&mut self, by: f32, viewport: f32) -> bool {
        let Some(elastic) = &mut self.elastic else {
            return self.go(by);
        };
        let before = (self.scrolled, elastic.offset());
        self.scrolled = elastic.drag(self.scrolled, by, self.travel, viewport);
        before != (self.scrolled, elastic.offset())
    }

    pub(super) fn go_to(&mut self, to: f64) -> bool {
        self.published_offset = to;
        if to == self.scrolled {
            return false;
        }
        self.stop();
        self.scrolled = to.max(self.travel.least);
        self.sought = None;
        if self.scrolled > self.travel.most {
            self.search();
        }
        true
    }

    #[cold]
    fn search(&mut self) {
        self.scrolled = self.scrolled.min(FARTHEST);
        self.sought = Some(self.scrolled);
    }

    pub(super) fn go_on_searching(&mut self) {
        if let Some(to) = self.sought {
            self.scrolled = self.travel.clamp(to);
        }
    }

    pub(super) fn glide_to(&mut self, to: f64, viewport: f32) {
        let to = if to.is_nan() { f64::MIN } else { to };
        let (goal, longest) = (self.travel.clamp(to), LONGEST_GLIDE * f64::from(viewport));
        self.scrolled = self.scrolled.clamp(goal - longest, goal + longest);
        self.momentum.go_to(to);
    }

    pub(super) fn jump_and_tell(&mut self, to: f64) {
        let last_told = self.published_offset;
        self.go_to(to);
        self.published_offset = last_told;
    }

    pub(super) fn aim_again(&mut self) {
        let (travel, scrolled) = (self.travel, self.scrolled);
        self.momentum.aim(|goal| travel.clamp(goal) - scrolled);
    }

    pub(super) fn release_edge(&mut self, speed: f32, viewport: f32) -> bool {
        let is_past_an_end = self.overscroll() != 0.0;
        let elastic = self.elastic.as_mut().filter(|_| is_past_an_end);
        elastic.is_some_and(|elastic| elastic.release(speed, viewport))
    }

    fn keep_within_ends(&mut self, may_be_pulled: bool) {
        let travel = self.travel;
        self.scrolled = travel.clamp(self.scrolled);
        if let Some(elastic) = &mut self.elastic {
            let by = elastic.offset();
            if (by < 0.0 && self.scrolled > travel.least)
                || (by > 0.0 && self.scrolled < travel.most)
                || (by != 0.0 && !travel.is_any() && !may_be_pulled)
            {
                elastic.reset();
            }
        }
    }
}
