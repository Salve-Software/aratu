//! A way that the content of a pane goes, along an axis: how far it went, how far it may, and what
//! moves it.

use aratu_layout::Axis;
use aratu_reactive::{Effect, Signal};

use super::elastic::Elastic;
use super::indicator::Indicator;
use super::momentum::Momentum;
use super::travel::Travel;

const FARTHEST: f64 = 1e12;

pub(super) struct Way {
    pub(super) axis: Axis,
    pub(super) scrolled: f64,
    pub(super) base: f64,
    pub(super) travel: Travel,
    pub(super) content_insets: [f32; 2],
    pub(super) paged: bool,
    pub(super) elastic: Option<Elastic>,
    pub(super) momentum: Momentum,
    pub(super) released_at: Option<f64>,
    pub(super) position: Option<Signal<f64>>,
    pub(super) position_effect: Option<Effect>,
    pub(super) published_offset: f64,
    pub(super) indicator: Option<Indicator>,
}

impl Way {
    pub(super) fn new(axis: Axis) -> Self {
        Self {
            axis,
            scrolled: 0.0,
            base: 0.0,
            travel: Travel::default(),
            content_insets: [0.0, 0.0],
            paged: false,
            elastic: None,
            momentum: Momentum::default(),
            released_at: None,
            position: None,
            position_effect: None,
            published_offset: 0.0,
            indicator: None,
        }
    }

    pub(super) fn overscroll(&self) -> f64 {
        self.elastic.as_ref().map_or(0.0, Elastic::offset)
    }

    pub(super) fn has_inertia(&self, is_dragged: bool) -> bool {
        self.momentum.is_moving() || (self.overscroll() != 0.0 && !is_dragged)
    }

    pub(super) fn can_follow(&self, finger: f32) -> bool {
        if finger > 0.0 {
            self.scrolled > self.travel.least
        } else {
            self.scrolled < self.travel.most
        }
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
        let start = self.travel.least;
        self.scrolled = if to.is_nan() {
            start
        } else {
            to.clamp(start, FARTHEST)
        };
        true
    }

    pub(super) fn release_edge(&mut self, speed: f32, viewport: f32) -> bool {
        let is_past_an_end = self.overscroll() != 0.0;
        let elastic = self.elastic.as_mut().filter(|_| is_past_an_end);
        elastic.is_some_and(|elastic| elastic.release(speed, viewport))
    }

    pub(super) fn keep_within_ends(&mut self) {
        let travel = self.travel;
        self.scrolled = travel.clamp(self.scrolled);
        if let Some(elastic) = &mut self.elastic {
            let by = elastic.offset();
            if (by < 0.0 && self.scrolled > travel.least)
                || (by > 0.0 && self.scrolled < travel.most)
                || (by != 0.0 && !travel.is_any())
            {
                elastic.reset();
            }
        }
    }
}
