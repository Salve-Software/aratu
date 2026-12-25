//! Signals that tell whether an end of the content of a scroll element is near.

use std::time::{Duration, Instant};

use aratu_reactive::Signal;

use super::Host;
use super::glide::Glide;
use super::panes::Pane;

#[derive(Clone, Copy)]
pub(crate) enum Edge {
    Start,
    End,
}

#[derive(Clone, Copy)]
pub(crate) struct EdgeWatch {
    pub(crate) edge: Edge,
    pub(crate) within: f64,
    pub(crate) is_near: Signal<bool>,
}

impl Pane {
    fn is_near(&self, watch: &EdgeWatch, scrolled: f64) -> bool {
        let left = match watch.edge {
            Edge::Start => scrolled - self.way.travel.least,
            Edge::End => self.way.travel.most - scrolled,
        };
        left <= watch.within
    }
}

impl Host {
    pub(super) fn edges_near(&self) -> Vec<(Signal<bool>, bool)> {
        let mut told = Vec::new();
        for &index in &self.panes.scrollers {
            let pane = &self.panes[index];
            if pane.watches.is_empty() {
                continue;
            }
            let (scrolled, _) = self.scroll_range(index, &pane.way, Duration::ZERO);
            let near = |watch: &EdgeWatch| (watch.is_near, pane.is_near(watch, scrolled));
            told.extend(pane.watches.iter().map(near));
        }
        told
    }

    // So that a glide that the system plays goes on without the app until then.
    pub(super) fn next_edge(&self, glide: &Glide, now: Instant) -> Option<Instant> {
        let pane = &self.panes[glide.pane];
        let watches = pane.watches.iter();
        let told = watches.filter(|watch| watch.is_near.is_alive());
        let told: Vec<_> = told
            .map(|watch| (watch, watch.is_near.get_untracked()))
            .collect();
        let changes = |scrolled: f64| {
            let mut told = told.iter();
            told.any(|(watch, was_near)| pane.is_near(watch, scrolled) != *was_near)
        };
        glide.first_time_after(now, pane.way.axis, changes)
    }
}
