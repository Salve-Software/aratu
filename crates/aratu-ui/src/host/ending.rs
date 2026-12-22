//! Scroll elements that go along with the end of their content when it comes nearer than they had
//! scrolled, on the spring of what is in them.

use std::rc::Rc;

use aratu_reactive::{Signal, signal, unowned};

use super::bindings::{Binding, Motion, bind};
use super::elastic::Elastic;
use super::panes::Pane;
use super::shift::Aside;
use super::{Host, with};
use crate::Spring;

/// How much further than where it has scrolled to a scroll element still shows.
pub(super) struct Lag {
    signal: Signal<f32>,
    by: f32,
}

/// A scroll element that something in went on a spring, which one, and by how much its end is
/// nearer than where it had scrolled to.
pub(super) struct Sprung {
    pane: usize,
    model: Spring,
    nearer: f32,
}

impl Pane {
    /// How far past where it has scrolled to a scroll element shows, by a finger or a spring.
    pub(super) fn pull(&self) -> f64 {
        let pulled = self.elastic.as_ref().map_or(0.0, Elastic::offset);
        pulled + self.lag.as_ref().map_or(0.0, |lag| f64::from(lag.by))
    }
}

impl Host {
    pub(super) fn set_lag(&mut self, pane: usize, by: f32) {
        if let Some(lag) = &mut self.panes[pane].lag
            && lag.by != by
        {
            lag.by = by;
            self.due.scroll = true;
        }
    }

    /// Notes that an element goes on a spring in the scroll element around it, if there is one.
    pub(super) fn note_spring(&mut self, node: usize, model: Spring) {
        let own = self.panes.moved[node].unwrap_or(0);
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(own), outward);
        if let Some(pane) = around.find(|pane| self.panes[*pane].node.is_some()) {
            self.note_spring_in(pane, model);
        }
    }

    /// Notes that something goes on a spring in a scroll element.
    pub(super) fn note_spring_in(&mut self, pane: usize, model: Spring) {
        if self.passing.sprung.iter().all(|sprung| sprung.pane != pane) {
            self.passing.sprung.push(Sprung {
                pane,
                model,
                nearer: 0.0,
            });
        }
    }

    /// By how much the end of a scroll element came nearer than where it had scrolled to.
    pub(super) fn nearer(&self, pane: usize) -> f64 {
        let mut sprung = self.passing.sprung.iter();
        let sprung = sprung.find(|sprung| sprung.pane == pane);
        sprung.map_or(0.0, |sprung| f64::from(sprung.nearer))
    }

    /// Has a scroll element that nothing else moves lag behind an end that came nearer.
    pub(super) fn fall_behind(&mut self, pane: usize, by: f64) {
        let moves = self.is_dragging() || self.coasts(pane);
        let mut sprung = self.passing.sprung.iter_mut();
        if let Some(sprung) = sprung.find(|sprung| sprung.pane == pane && !moves) {
            sprung.nearer = by as f32;
        }
    }
}

/// What has scroll elements go to their ends as what is in them goes to its place.
pub(super) fn laggards() -> Vec<Aside> {
    let sprung = with(|host| std::mem::take(&mut host.passing.sprung));
    let lags = sprung.into_iter().filter(|sprung| sprung.nearer > 0.0);
    lags.map(|sprung| (lag_of(sprung.pane), sprung.nearer, sprung.model))
        .collect()
}

/// The signal of how far a scroll element lags, made the first time for as long as it is there.
fn lag_of(pane: usize) -> Signal<f32> {
    let (known, owner) = with(|host| {
        let pane = &host.panes[pane];
        (pane.lag.as_ref().map(|lag| lag.signal), pane.owner)
    });
    if let Some(signal) = known {
        return signal;
    }
    let make = || {
        let lag = signal(0.0);
        let motion = Motion {
            lag: Some(lag),
            ..Motion::default()
        };
        bind(vec![Binding::Motion(pane, Rc::new(motion))]);
        lag
    };
    let signal = match owner {
        Some(owner) => owner.run(make),
        None => unowned(make),
    };
    with(|host| host.panes[pane].lag = Some(Lag { signal, by: 0.0 }));
    signal
}
