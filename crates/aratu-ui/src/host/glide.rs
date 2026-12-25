//! Scrolling by inertia, computed ahead so that the backend can play it.

use std::time::{Duration, Instant};

use aratu_reactive::Signal;

use super::baking::{BAKE_STEP, MAX_BAKED_STEPS};
use super::elastic::Elastic;
use super::momentum::Momentum;
use super::{Host, with};
use crate::clock;
use crate::heights::Heights;

const MOUNT_LEAD: Duration = Duration::from_millis(50);
pub(super) const MOUNT_WINDOW: Duration = Duration::from_millis(100);

#[derive(Clone)]
struct InertiaSource {
    scrolled: f64,
    momentum: Momentum,
    elastic: Option<Elastic>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GlidePosition {
    scrolled: f64,
    overscroll: f64,
}

pub(super) struct Glide {
    pub(super) pane: usize,
    start: Instant,
    source: InertiaSource,
    positions: Vec<GlidePosition>,
}

impl Glide {
    fn step_at(&self, now: Instant) -> usize {
        let elapsed = now.saturating_duration_since(self.start).as_nanos();
        ((elapsed / BAKE_STEP.as_nanos()) as usize).min(self.positions.len() - 1)
    }

    fn at_step(&self, step: usize) -> Instant {
        self.start + BAKE_STEP * step as u32
    }

    pub(super) fn steps(&self) -> u32 {
        self.positions.len() as u32 - 1
    }

    fn end(&self) -> Instant {
        self.at_step(self.positions.len() - 1)
    }

    pub(super) fn first_time_after(
        &self,
        now: Instant,
        is_reached: impl Fn(f64) -> bool,
    ) -> Option<Instant> {
        let from = self.step_at(now);
        let mut steps = self.positions[from..].iter();
        let step = steps.position(|position| is_reached(position.scrolled))?;
        Some(self.at_step(from + step))
    }

    fn span(&self, now: Instant, reach: Duration) -> (f64, f64) {
        let steps = self.step_at(now)..=self.step_at(now + reach);
        let positions = self.positions[steps].iter();
        positions.fold((f64::MAX, f64::MIN), |(least, most), position| {
            let shown = position.scrolled + position.overscroll;
            (least.min(shown), most.max(shown))
        })
    }
}

impl Host {
    pub(super) fn advance_inertia(&mut self, dt: f32, now: Option<f64>) -> bool {
        let mut scrolling = false;
        for at in 0..self.panes.scrollers.len() {
            let index = self.panes.scrollers[at];
            let released = self.panes[index].released_at.take();
            let since_release = released.zip(now).map(|(then, now)| (now - then) as f32);
            let dt = since_release
                .map_or(dt, |since_release| dt.min(since_release))
                .max(0.0);
            scrolling |= self.advance_pane_inertia(index, dt);
        }
        scrolling
    }

    fn advance_pane_inertia(&mut self, index: usize, dt: f32) -> bool {
        let dragged = self.is_dragged(index);
        let pane = &mut self.panes[index];
        if let Some(elastic) = &mut pane.elastic
            && elastic.offset() != 0.0
        {
            self.pending.scroll |= !dragged;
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
        let edge = if step.distance > 0.0 {
            pane.travel.most
        } else {
            pane.travel.least
        };
        let at_edge = pane.elastic.is_none() && pane.scrolled == edge;
        if returning || !moved || at_edge {
            pane.momentum.stop();
        }
        returning || (step.moving && moved && !at_edge)
    }

    pub(super) fn has_inertia(&self, index: usize) -> bool {
        let pane = &self.panes[index];
        let pulled = pane
            .elastic
            .as_ref()
            .is_some_and(|elastic| elastic.offset() != 0.0);
        let dragged = self.is_dragged(index);
        pane.momentum.is_moving() || (pulled && !dragged)
    }

    pub(super) fn needs_inertia_frames(&self) -> bool {
        let mut scrollers = self.panes.scrollers.iter();
        scrollers.any(|pane| self.has_inertia(*pane))
    }

    pub(super) fn panes_with_inertia(&self) -> Option<Vec<usize>> {
        let panes = self.panes.scrollers.iter().copied();
        let scrolling: Vec<usize> = panes.filter(|pane| self.has_inertia(*pane)).collect();
        let is_measured = |pane: &usize| {
            let rows = self.panes[*pane].rows.as_ref();
            rows.is_some_and(|rows| matches!(rows.heights, Heights::Measured(_)))
        };
        (!scrolling.iter().any(is_measured)).then_some(scrolling)
    }

    pub(super) fn can_bake(&mut self) -> bool {
        let is_calm = self.motions.skip_frames == 0;
        self.motions.skip_frames = self.motions.skip_frames.saturating_sub(1);
        is_calm && !self.is_dragging()
    }

    pub(super) fn compute_glides(&mut self, scrolling: &[usize], start: Instant) -> bool {
        for &pane in scrolling {
            let source = self.inertia_source(pane);
            let mut positions = vec![self.glide_position(pane)];
            while positions.len() <= MAX_BAKED_STEPS as usize {
                let moving = self.advance_pane_inertia(pane, BAKE_STEP.as_secs_f32());
                positions.push(self.glide_position(pane));
                if !moving {
                    break;
                }
            }
            self.motions.glides.push(Glide {
                pane,
                start,
                source,
                positions,
            });
        }
        let settled = !scrolling.iter().any(|pane| self.has_inertia(*pane));
        if !settled {
            for glide in std::mem::take(&mut self.motions.glides) {
                self.start_glide(glide.pane, glide.source);
            }
        }
        settled
    }

    fn inertia_source(&self, index: usize) -> InertiaSource {
        let pane = &self.panes[index];
        InertiaSource {
            scrolled: pane.scrolled,
            momentum: pane.momentum.clone(),
            elastic: pane.elastic.clone(),
        }
    }

    fn glide_position(&self, index: usize) -> GlidePosition {
        let pane = &self.panes[index];
        GlidePosition {
            scrolled: pane.scrolled,
            overscroll: pane.elastic.as_ref().map_or(0.0, Elastic::offset),
        }
    }

    fn start_glide(&mut self, index: usize, start: InertiaSource) {
        let pane = &mut self.panes[index];
        pane.scrolled = start.scrolled;
        pane.momentum = start.momentum;
        pane.elastic = start.elastic;
    }

    pub(super) fn place_glides(&mut self, glides: &[Glide], step: u32) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in glides {
            let last = glide.positions.len() - 1;
            let GlidePosition {
                scrolled,
                overscroll,
            } = glide.positions[last.min(step as usize)];
            let pane = &mut self.panes[glide.pane];
            pane.scrolled = scrolled;
            if let Some(elastic) = &mut pane.elastic {
                elastic.hold(overscroll);
            }
            positions.extend(pane.position.map(|position| (position, scrolled)));
        }
        positions
    }

    pub(super) fn unbake_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in std::mem::take(&mut self.motions.glides) {
            let step = BAKE_STEP.as_secs_f32();
            let mut left = now.saturating_duration_since(glide.start).as_secs_f32();
            self.start_glide(glide.pane, glide.source);
            while left > 0.0 && self.advance_pane_inertia(glide.pane, left.min(step)) {
                left -= step;
            }
            self.pending.scroll = true;
            let pane = &mut self.panes[glide.pane];
            pane.published_offset = pane.scrolled;
            positions.extend(pane.position.map(|position| (position, pane.scrolled)));
        }
        positions
    }

    pub(super) fn update_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        self.motions.glides.retain(|glide| now < glide.end());
        let mut scrolled = Vec::new();
        for glide in &self.motions.glides {
            let pane = &mut self.panes[glide.pane];
            let position = glide.positions[glide.step_at(now)];
            pane.published_offset = position.scrolled;
            scrolled.extend(pane.position.map(|signal| (signal, position.scrolled)));
        }
        scrolled
    }

    pub(super) fn end_glide(&mut self, pane: usize) {
        let before = self.motions.glides.len();
        self.motions.glides.retain(|glide| glide.pane != pane);
        self.pending.scroll |= self.motions.glides.len() != before;
    }

    pub(super) fn scroll_range(&self, pane: usize, reach: Duration) -> (f64, f64) {
        let glide = self.motions.glides.iter().find(|glide| glide.pane == pane);
        glide.map_or_else(
            || (self.panes[pane].scrolled, self.panes[pane].scrolled),
            |glide| glide.span(clock::now(), reach),
        )
    }

    pub(super) fn next_glide_event(&self, now: Instant) -> Option<Instant> {
        let due = |glide: &Glide| {
            let steps = glide.step_at(now)..glide.positions.len();
            let unready = steps.into_iter().find(|step| {
                let GlidePosition {
                    scrolled,
                    overscroll,
                } = glide.positions[*step];
                !self.is_ready_at(glide.pane, scrolled + overscroll)
            });
            let mount = unready.map_or(glide.end(), |step| {
                let shows = glide.at_step(step).checked_sub(MOUNT_LEAD);
                shows.unwrap().max(now)
            });
            let edge = self.next_edge(glide, now);
            edge.map_or(mount, |edge| edge.min(mount))
        };
        self.motions.glides.iter().map(due).min()
    }

    #[cfg(test)]
    pub(super) fn age_glides(&mut self, by: Duration) {
        for glide in &mut self.motions.glides {
            glide.start -= by;
        }
    }

    #[cfg(test)]
    pub(super) fn empty_steps(&self, wait: Duration) -> usize {
        let now = clock::now();
        let unready = |glide: &Glide| {
            let steps = glide.step_at(now)..=glide.step_at(now + wait);
            let shown = glide.positions[steps]
                .iter()
                .map(|position| position.scrolled + position.overscroll);
            shown
                .filter(|shown| !self.is_ready_at(glide.pane, *shown))
                .count()
        };
        self.motions.glides.iter().map(unready).sum()
    }

    fn is_ready_at(&self, index: usize, scrolled: f64) -> bool {
        self.has_rows_at(index, scrolled) && self.is_drawn_at(index, scrolled)
    }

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

pub(crate) fn next_glide_event() -> Option<Instant> {
    with(|host| host.next_glide_event(clock::now()))
}
