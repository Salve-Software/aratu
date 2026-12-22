//! Scroll elements that coast by themselves: all of the way is known when the finger lets go.

use std::time::{Duration, Instant};

use aratu_reactive::Signal;

use super::baking::{BAKE_STEP, MOST_STEPS};
use super::elastic::Elastic;
use super::momentum::Momentum;
use super::{Host, with};
use crate::clock;
use crate::heights::Heights;

/// How long a row is mounted before it comes into sight, at least.
const LEAD: Duration = Duration::from_millis(50);
/// How far ahead rows are mounted each time.
pub(super) const REACH: Duration = Duration::from_millis(100);

/// What takes a scroll element on after the finger lets go.
#[derive(Clone)]
struct Drift {
    scrolled: f64,
    momentum: Momentum,
    elastic: Option<Elastic>,
}

/// Where a scroll element is at a step: how far it scrolled, and how far past an edge it is pulled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    scrolled: f64,
    pull: f64,
}

/// A coasting scroll element the scene was told about: how it set off, and each step from then on.
pub(super) struct Glide {
    pub(super) pane: usize,
    since: Instant,
    start: Drift,
    spots: Vec<Spot>,
}

impl Glide {
    fn step_at(&self, now: Instant) -> usize {
        let gone = now.saturating_duration_since(self.since).as_nanos();
        ((gone / BAKE_STEP.as_nanos()) as usize).min(self.spots.len() - 1)
    }

    fn at_step(&self, step: usize) -> Instant {
        self.since + BAKE_STEP * step as u32
    }

    pub(super) fn steps(&self) -> u32 {
        self.spots.len() as u32 - 1
    }

    fn end(&self) -> Instant {
        self.at_step(self.spots.len() - 1)
    }

    /// The least and the most the element is scrolled by, from an instant until some time later.
    fn span(&self, now: Instant, reach: Duration) -> (f64, f64) {
        let steps = self.step_at(now)..=self.step_at(now + reach);
        let spots = self.spots[steps].iter();
        spots.fold((f64::MAX, f64::MIN), |(least, most), spot| {
            let shown = spot.scrolled + spot.pull;
            (least.min(shown), most.max(shown))
        })
    }
}

impl Host {
    /// RegionMoves what is coasting by `dt` seconds of it; `true` while something still moves.
    pub(super) fn coast(&mut self, dt: f32, now: Option<f64>) -> bool {
        let mut coasting = false;
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            let released = self.panes[index].released_at.take();
            let idle = released.zip(now).map(|(then, now)| (now - then) as f32);
            let dt = idle.map_or(dt, |idle| dt.min(idle)).max(0.0);
            coasting |= self.coast_pane(index, dt);
        }
        coasting
    }

    /// RegionMoves one scroll element by `dt` seconds of its coasting; `true` while it still moves.
    fn coast_pane(&mut self, index: usize, dt: f32) -> bool {
        let dragged = self.is_dragged(index);
        let pane = &mut self.panes[index];
        if let Some(elastic) = &mut pane.elastic
            && elastic.offset() != 0.0
        {
            self.due.scroll |= !dragged;
            return !dragged && elastic.advance(dt);
        }
        let Some(step) = pane.momentum.advance(dt) else {
            return false;
        };
        if step.distance == 0.0 {
            return step.moving;
        }
        let moved = self.drag_by(index, step.distance);
        let returning = self.release_edge(index, step.velocity);
        let pane = &mut self.panes[index];
        let edge = match step.distance > 0.0 {
            true => pane.extent,
            false => 0.0,
        };
        let at_edge = pane.elastic.is_none() && pane.scrolled == edge;
        if returning || !moved || at_edge {
            pane.momentum.stop();
        }
        returning || (step.moving && moved && !at_edge)
    }

    pub(super) fn coasts(&self, index: usize) -> bool {
        let pane = &self.panes[index];
        let pulled = pane
            .elastic
            .as_ref()
            .is_some_and(|elastic| elastic.offset() != 0.0);
        let dragged = self.is_dragged(index);
        pane.momentum.is_moving() || (pulled && !dragged)
    }

    /// Whether some scroll element needs a frame each time the display takes one.
    pub(super) fn is_coasting(&self) -> bool {
        self.panes.order.iter().any(|pane| self.coasts(*pane))
    }

    /// The scroll elements that coast; `None` when one learns its rows' heights as it goes.
    pub(super) fn coasting(&self) -> Option<Vec<usize>> {
        let panes = self.panes.order.iter().copied();
        let coasting: Vec<usize> = panes.filter(|pane| self.coasts(*pane)).collect();
        let learns = |pane: &usize| {
            let rows = self.panes[*pane].rows.as_ref();
            rows.is_some_and(|rows| matches!(rows.heights, Heights::Measured(_)))
        };
        (!coasting.iter().any(learns)).then_some(coasting)
    }

    /// Whether nothing holds the motion back: no finger moves anything, and nothing just changed.
    pub(super) fn is_calm(&mut self) -> bool {
        let calm = self.motions.restless == 0;
        self.motions.restless = self.motions.restless.saturating_sub(1);
        calm && !self.is_dragging()
    }

    /// Works out how scroll elements go on, leaving them at rest; `false` if one takes too long.
    pub(super) fn foresee(&mut self, coasting: &[usize], since: Instant) -> bool {
        for &pane in coasting {
            let start = self.drift(pane);
            let mut spots = vec![self.spot(pane)];
            while spots.len() <= MOST_STEPS as usize {
                let moving = self.coast_pane(pane, BAKE_STEP.as_secs_f32());
                spots.push(self.spot(pane));
                if !moving {
                    break;
                }
            }
            self.motions.glides.push(Glide {
                pane,
                since,
                start,
                spots,
            });
        }
        let settled = !coasting.iter().any(|pane| self.coasts(*pane));
        if !settled {
            for glide in std::mem::take(&mut self.motions.glides) {
                self.set_off(glide.pane, glide.start);
            }
        }
        settled
    }

    fn drift(&self, index: usize) -> Drift {
        let pane = &self.panes[index];
        Drift {
            scrolled: pane.scrolled,
            momentum: pane.momentum.clone(),
            elastic: pane.elastic.clone(),
        }
    }

    fn spot(&self, index: usize) -> Spot {
        let pane = &self.panes[index];
        Spot {
            scrolled: pane.scrolled,
            pull: pane.elastic.as_ref().map_or(0.0, Elastic::offset),
        }
    }

    fn set_off(&mut self, index: usize, start: Drift) {
        let pane = &mut self.panes[index];
        pane.scrolled = start.scrolled;
        pane.momentum = start.momentum;
        pane.elastic = start.elastic;
    }

    /// Puts elements where they will be at a step, and returns the positions of the ones tied.
    pub(super) fn put(&mut self, glides: &[Glide], step: u32) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in glides {
            let last = glide.spots.len() - 1;
            let Spot { scrolled, pull } = glide.spots[last.min(step as usize)];
            let pane = &mut self.panes[glide.pane];
            pane.scrolled = scrolled;
            if let Some(elastic) = &mut pane.elastic {
                elastic.hold(pull);
            }
            positions.extend(pane.position.map(|position| (position, scrolled)));
        }
        positions
    }

    /// Takes the gliding elements back: each where it is at an instant, going on from there.
    pub(super) fn take_back_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in std::mem::take(&mut self.motions.glides) {
            let step = BAKE_STEP.as_secs_f32();
            let mut left = now.saturating_duration_since(glide.since).as_secs_f32();
            self.set_off(glide.pane, glide.start);
            while left > 0.0 && self.coast_pane(glide.pane, left.min(step)) {
                left -= step;
            }
            self.due.scroll = true;
            let pane = &mut self.panes[glide.pane];
            pane.published = pane.scrolled;
            positions.extend(pane.position.map(|position| (position, pane.scrolled)));
        }
        positions
    }

    /// Lets go of the elements that came to rest, and tells how far the others are scrolled now.
    pub(super) fn catch_up_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        self.motions.glides.retain(|glide| now < glide.end());
        let mut scrolled = Vec::new();
        for glide in &self.motions.glides {
            let pane = &mut self.panes[glide.pane];
            let spot = glide.spots[glide.step_at(now)];
            pane.published = spot.scrolled;
            scrolled.extend(pane.position.map(|position| (position, spot.scrolled)));
        }
        scrolled
    }

    /// Stops an element the scene was taking along, wherever it is.
    pub(super) fn end_glide(&mut self, pane: usize) {
        let before = self.motions.glides.len();
        self.motions.glides.retain(|glide| glide.pane != pane);
        self.due.scroll |= self.motions.glides.len() != before;
    }

    /// The least and the most a pane is scrolled by, now or soon.
    pub(super) fn reach_of(&self, pane: usize, reach: Duration) -> (f64, f64) {
        let glide = self.motions.glides.iter().find(|glide| glide.pane == pane);
        glide.map_or_else(
            || (self.panes[pane].scrolled, self.panes[pane].scrolled),
            |glide| glide.span(clock::now(), reach),
        )
    }

    /// When some gliding element comes to rest, or needs rows that are not mounted yet.
    pub(super) fn glide_due(&self, now: Instant) -> Option<Instant> {
        let due = |glide: &Glide| {
            let steps = glide.step_at(now)..glide.spots.len();
            let bare = steps.into_iter().find(|step| {
                let Spot { scrolled, pull } = glide.spots[*step];
                !self.is_ready_at(glide.pane, scrolled + pull)
            });
            match bare {
                Some(step) => (glide.at_step(step) - LEAD).max(now),
                None => glide.end(),
            }
        };
        self.motions.glides.iter().map(due).min()
    }

    /// Makes what the scene was told older, as if the time had passed.
    #[cfg(test)]
    pub(super) fn pass(&mut self, by: Duration) {
        for glide in &mut self.motions.glides {
            glide.since -= by;
        }
    }

    /// The steps, until some time from now, at which something gliding shows what is not there.
    #[cfg(test)]
    pub(super) fn bare_for(&self, wait: Duration) -> usize {
        let now = clock::now();
        let bare = |glide: &Glide| {
            let steps = glide.step_at(now)..=glide.step_at(now + wait);
            let shown = glide.spots[steps]
                .iter()
                .map(|spot| spot.scrolled + spot.pull);
            shown
                .filter(|shown| !self.is_ready_at(glide.pane, *shown))
                .count()
        };
        self.motions.glides.iter().map(bare).sum()
    }

    /// Whether all that an element shows when it is scrolled this far is in the scene.
    fn is_ready_at(&self, index: usize, scrolled: f64) -> bool {
        self.has_rows_at(index, scrolled) && self.is_lit_at(index, scrolled)
    }

    /// Whether every row a list shows when it is scrolled this far is mounted.
    fn has_rows_at(&self, index: usize, scrolled: f64) -> bool {
        let pane = &self.panes[index];
        let (Some(rows), Some(node)) = (&pane.rows, pane.node) else {
            return true;
        };
        let frame = self.nodes.frames[node];
        let top = scrolled - f64::from(self.nodes.frames[rows.spacer].y - frame.y);
        let (first, last) = rows
            .heights
            .visible(top, top + f64::from(frame.h), rows.gap);
        rows.window.0 <= first && last <= rows.window.1
    }
}

/// When a scroll element the scene takes along needs rows mounted, or comes to rest.
pub(crate) fn glide_due() -> Option<Instant> {
    with(|host| host.glide_due(clock::now()))
}
