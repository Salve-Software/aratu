//! Scrolling by inertia, computed ahead so that the backend can play it.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use aratu_layout::Axis;
use aratu_reactive::Signal;
use smallvec::SmallVec;

use super::Host;
use super::baking::{BAKE_STEP, MAX_BAKED_STEPS};
use super::elastic::Elastic;
use super::less_motion::is_asked;
use super::momentum::Momentum;
use super::way::Way;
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
struct GlidePosition {
    scrolled: f64,
    overscroll: f64,
}

struct Course {
    axis: Axis,
    source: InertiaSource,
    positions: Vec<GlidePosition>,
}

// What goes both ways has a course for each, and one may end before the other.
pub(super) struct Glide {
    pub(super) pane: usize,
    start: Instant,
    courses: SmallVec<[Course; 1]>,
}

impl Course {
    fn at(&self, step: usize) -> GlidePosition {
        self.positions[step.min(self.positions.len() - 1)]
    }

    fn shown_at(&self, step: usize) -> f64 {
        let GlidePosition {
            scrolled,
            overscroll,
        } = self.at(step);
        scrolled + overscroll
    }
}

impl Glide {
    fn step_at(&self, now: Instant) -> usize {
        let elapsed = now.saturating_duration_since(self.start).as_nanos();
        ((elapsed / BAKE_STEP.as_nanos()) as usize).min(self.last())
    }

    fn at_step(&self, step: usize) -> Instant {
        self.start + BAKE_STEP * step as u32
    }

    fn last(&self) -> usize {
        let steps = self.courses.iter().map(|course| course.positions.len() - 1);
        steps.max().unwrap_or(0)
    }

    pub(super) fn steps(&self) -> u32 {
        self.last() as u32
    }

    fn end(&self) -> Instant {
        self.at_step(self.last())
    }

    fn along(&self, axis: Axis) -> Option<&Course> {
        self.courses.iter().find(|course| course.axis == axis)
    }

    pub(super) fn first_time_after(
        &self,
        now: Instant,
        axis: Axis,
        is_reached: impl Fn(f64) -> bool,
    ) -> Option<Instant> {
        let course = self.along(axis)?;
        let mut steps = self.step_at(now)..=self.last();
        let step = steps.find(|step| is_reached(course.at(*step).scrolled))?;
        Some(self.at_step(step))
    }

    fn span(&self, axis: Axis, now: Instant, reach: Duration) -> Option<(f64, f64)> {
        let course = self.along(axis)?;
        let steps = self.step_at(now)..=self.step_at(now + reach);
        let shown = steps.map(|step| course.shown_at(step));
        let span = shown.fold((f64::MAX, f64::MIN), |(least, most), shown| {
            (least.min(shown), most.max(shown))
        });
        Some(span)
    }
}

impl Way {
    fn source(&self) -> InertiaSource {
        InertiaSource {
            scrolled: self.scrolled,
            momentum: self.momentum.clone(),
            elastic: self.elastic.clone(),
        }
    }

    fn glide_position(&self) -> GlidePosition {
        GlidePosition {
            scrolled: self.scrolled,
            overscroll: self.overscroll(),
        }
    }

    fn start_again(&mut self, source: InertiaSource) {
        self.scrolled = source.scrolled;
        self.momentum = source.momentum;
        self.elastic = source.elastic;
    }
}

impl Host {
    pub(super) fn advance_inertia(&mut self, dt: f32, now: Option<f64>) -> bool {
        let mut scrolling = false;
        for at in 0..self.panes.scrollers.len() {
            let index = self.panes.scrollers[at];
            let pane = &self.panes[index];
            if pane.ways().all(Way::is_at_rest) {
                continue;
            }
            let (axis, goes_both_ways) = (pane.way.axis, pane.across.is_some());
            scrolling |= self.advance_since_release(index, axis, dt, now);
            if goes_both_ways {
                scrolling |= self.advance_since_release(index, axis.other(), dt, now);
            }
        }
        scrolling
    }

    fn advance_since_release(
        &mut self,
        index: usize,
        axis: Axis,
        dt: f32,
        now: Option<f64>,
    ) -> bool {
        let way = self.panes[index].way_along_mut(axis);
        let released = way.and_then(|way| way.released_at.take());
        let since_release = released.zip(now).map(|(then, now)| (now - then) as f32);
        let dt = since_release.map_or(dt, |since_release| dt.min(since_release));
        self.advance_along(index, axis, dt.max(0.0))
    }

    fn advance_along(&mut self, index: usize, axis: Axis, dt: f32) -> bool {
        let dragged = self.is_dragged(index);
        let Some(way) = self.panes[index].way_along_mut(axis) else {
            return false;
        };
        if let Some(elastic) = &mut way.elastic
            && elastic.offset() != 0.0
        {
            if dragged {
                return false;
            }
            let goes_on = elastic.advance(dt);
            self.place_again(index);
            return goes_on;
        }
        way.aim_again();
        let Some(step) = way.momentum.advance(dt) else {
            return false;
        };
        if step.distance == 0.0 {
            return step.moving;
        }
        let moved = self.drag_by(index, axis, step.distance);
        let returning = self.release_edge(index, axis, step.velocity);
        let Some(way) = self.panes[index].way_along_mut(axis) else {
            return false;
        };
        let edge = if step.distance > 0.0 {
            way.travel.most
        } else {
            way.travel.least
        };
        let at_edge = way.elastic.is_none() && way.scrolled == edge;
        if returning || !moved || at_edge {
            way.momentum.stop();
            if returning && is_asked() {
                way.stop();
                return false;
            }
        }
        returning || (step.moving && moved && !at_edge)
    }

    pub(super) fn has_inertia(&self, index: usize) -> bool {
        let is_dragged = || self.is_dragged(index);
        let mut ways = self.panes[index].ways();
        ways.any(|way| way.has_inertia(is_dragged))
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
            let is_dragged = || self.is_dragged(pane);
            let ways = self.panes[pane].ways();
            let moving = ways.filter(|way| way.has_inertia(is_dragged));
            let courses = moving.map(|way| Course {
                axis: way.axis,
                source: way.source(),
                positions: vec![way.glide_position()],
            });
            let mut courses: SmallVec<[Course; 1]> = courses.collect();
            for course in &mut courses {
                self.follow_course(pane, course);
            }
            self.motions.glides.push(Glide {
                pane,
                start,
                courses,
            });
        }
        let settled = !scrolling.iter().any(|pane| self.has_inertia(*pane));
        if !settled {
            for glide in std::mem::take(&mut self.motions.glides) {
                self.start_glide_again(glide);
            }
        }
        settled
    }

    fn follow_course(&mut self, pane: usize, course: &mut Course) {
        while course.positions.len() <= MAX_BAKED_STEPS as usize {
            let moving = self.advance_along(pane, course.axis, BAKE_STEP.as_secs_f32());
            let way = self.panes[pane].way_along(course.axis);
            course.positions.extend(way.map(Way::glide_position));
            if !moving {
                break;
            }
        }
    }

    fn start_glide_again(&mut self, glide: Glide) {
        for course in glide.courses {
            if let Some(way) = self.panes[glide.pane].way_along_mut(course.axis) {
                way.start_again(course.source);
            }
        }
    }

    pub(super) fn place_glides(&mut self, glides: &[Glide], step: u32) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in glides {
            for course in &glide.courses {
                let GlidePosition {
                    scrolled,
                    overscroll,
                } = course.at(step as usize);
                let Some(way) = self.panes[glide.pane].way_along_mut(course.axis) else {
                    continue;
                };
                way.scrolled = scrolled;
                if let Some(elastic) = &mut way.elastic {
                    elastic.hold(overscroll);
                }
                positions.extend(way.position.map(|position| (position, scrolled)));
            }
        }
        positions
    }

    pub(super) fn unbake_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        let mut positions = Vec::new();
        for glide in std::mem::take(&mut self.motions.glides) {
            let (pane, since) = (glide.pane, now.saturating_duration_since(glide.start));
            let axes: SmallVec<[Axis; 1]> = glide.courses.iter().map(|it| it.axis).collect();
            self.start_glide_again(glide);
            for axis in axes {
                let (step, mut left) = (BAKE_STEP.as_secs_f32(), since.as_secs_f32());
                while left > 0.0 && self.advance_along(pane, axis, left.min(step)) {
                    left -= step;
                }
                if let Some(way) = self.panes[pane].way_along_mut(axis) {
                    way.published_offset = way.scrolled;
                    positions.extend(way.position.map(|position| (position, way.scrolled)));
                }
            }
            self.place_all_in(pane);
        }
        positions
    }

    pub(super) fn update_glides(&mut self, now: Instant) -> Vec<(Signal<f64>, f64)> {
        self.motions.glides.retain(|glide| now < glide.end());
        let mut positions = Vec::new();
        for glide in &self.motions.glides {
            let step = glide.step_at(now);
            for course in &glide.courses {
                let scrolled = course.at(step).scrolled;
                if let Some(way) = self.panes.all[glide.pane].way_along_mut(course.axis) {
                    way.published_offset = scrolled;
                    positions.extend(way.position.map(|position| (position, scrolled)));
                }
            }
        }
        positions
    }

    pub(super) fn end_glide(&mut self, pane: usize) {
        let before = self.motions.glides.len();
        self.motions.glides.retain(|glide| glide.pane != pane);
        if self.motions.glides.len() != before {
            self.place_all_in(pane);
        }
    }

    pub(super) fn scroll_range(&self, pane: usize, way: &Way, reach: Duration) -> (f64, f64) {
        let glide = self.motions.glides.iter().find(|glide| glide.pane == pane);
        let span = glide.and_then(|glide| glide.span(way.axis, clock::now(), reach));
        span.unwrap_or((way.scrolled, way.scrolled))
    }

    pub(super) fn next_glide_event(&self, now: Instant) -> Option<Instant> {
        let due = |glide: &Glide| {
            let (first, last) = (glide.step_at(now), glide.last());
            let culls = self.has_culled_items_in(glide.pane);
            let unready = (first..=last).find(|step| !self.is_ready_at(glide, *step, culls));
            let ready = first..=unready.unwrap_or(last);
            let unready = self.first_step_with_no_header(glide, ready).or(unready);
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
            let culls = self.has_culled_items_in(glide.pane);
            steps
                .filter(|step| !self.is_ready_at(glide, *step, culls))
                .count()
        };
        self.motions.glides.iter().map(unready).sum()
    }

    fn is_ready_at(&self, glide: &Glide, step: usize, culls: bool) -> bool {
        let shown = |way: &Way| {
            let course = glide.along(way.axis);
            course.map_or(way.scrolled, |course| course.shown_at(step))
        };
        let scrolled = shown(&self.panes[glide.pane].way);
        self.has_rows_at(glide.pane, scrolled) && (!culls || self.is_drawn_at(glide.pane, shown))
    }

    fn first_step_with_no_header(
        &self,
        glide: &Glide,
        mut steps: RangeInclusive<usize>,
    ) -> Option<usize> {
        let rows = self.panes[glide.pane].rows.as_ref();
        rows.filter(|rows| rows.headers.is_some())?;
        let course = glide.along(Axis::Vertical)?;
        steps.find(|step| !self.has_header_at(glide.pane, course.shown_at(*step)))
    }

    fn has_rows_at(&self, index: usize, scrolled: f64) -> bool {
        let pane = &self.panes[index];
        let (Some(rows), Some([above, room])) = (&pane.rows, self.start_and_room_of_rows(index))
        else {
            return true;
        };
        let top = scrolled - above;
        let (first, last) = rows.heights.visible(top, top + room, rows.gap);
        rows.window.0 <= first && last <= rows.window.1
    }
}
