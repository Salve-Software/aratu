//! Animates a scroll element when its content shrinks past the scroll offset.

use aratu_reactive::{Signal, signal, unowned};

use super::bindings::{Binding, Motion, bind};
use super::layout_animation::SpringStart;
use super::panes::Pane;
use super::{Host, read, with};
use crate::Spring;

pub(super) struct EndLag {
    signal: Signal<f32>,
    by: f32,
    model: Spring,
}

pub(super) struct SpringingContent {
    pane: usize,
    model: Spring,
    nearer: f32,
}

impl SpringingContent {
    pub(super) fn lags(&self) -> bool {
        self.nearer > 0.0
    }
}

impl Pane {
    pub(super) fn overscroll(&self) -> f64 {
        self.way.overscroll() + self.lag.as_ref().map_or(0.0, |lag| f64::from(lag.by))
    }
}

impl Host {
    pub(super) fn set_lag(&mut self, pane: usize, by: f32) {
        if let Some(lag) = &mut self.panes[pane].lag
            && lag.by != by
        {
            lag.by = by;
            self.pending.scroll = true;
        }
    }

    pub(super) fn note_spring(&mut self, node: usize, model: Spring) {
        let own = self.panes.moved.get(node).unwrap_or(0);
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(own), outward);
        if let Some(pane) = around.find(|pane| self.panes[*pane].node.is_some()) {
            self.note_spring_in(pane, model);
        }
    }

    pub(super) fn note_spring_in(&mut self, pane: usize, model: Spring) {
        if self.exits.sprung.iter().all(|sprung| sprung.pane != pane) {
            self.exits.sprung.push(SpringingContent {
                pane,
                model,
                nearer: 0.0,
            });
        }
    }

    pub(super) fn overshoot(&self, pane: usize) -> f64 {
        let mut sprung = self.exits.sprung.iter();
        let sprung = sprung.find(|sprung| sprung.pane == pane);
        sprung.map_or(0.0, |sprung| f64::from(sprung.nearer))
    }

    pub(super) fn start_lag(&mut self, pane: usize, by: f64) {
        let moves = self.is_dragging() || self.has_inertia(pane);
        let mut sprung = self.exits.sprung.iter_mut();
        if let Some(sprung) = sprung.find(|sprung| sprung.pane == pane && !moves) {
            sprung.nearer += by as f32;
        }
    }

    // The signal of the one before went with what described the element.
    pub(super) fn go_on_lagging(&mut self, pane: usize, before: &EndLag) {
        self.note_spring_in(pane, before.model);
        self.start_lag(pane, f64::from(before.by));
        self.pending.scroll = true;
    }
}

pub(super) fn laggards(sprung: Vec<SpringingContent>) -> impl Iterator<Item = SpringStart> {
    let lags = sprung.into_iter().filter(SpringingContent::lags);
    lags.map(|sprung| {
        let signal = lag_of(sprung.pane, sprung.model);
        (signal, sprung.nearer, sprung.model)
    })
}

fn lag_of(pane: usize, model: Spring) -> Signal<f32> {
    let (known, owner) = read(|host| {
        let pane = &host.panes[pane];
        (pane.lag.as_ref().map(|lag| lag.signal), pane.owner)
    });
    if let Some(signal) = known {
        return signal;
    }
    let make = || {
        let lag = signal(0.0);
        bind(vec![Binding::Motions(pane, vec![Motion::Lag(lag)])]);
        lag
    };
    let signal = match owner {
        Some(owner) => owner.run(make),
        None => unowned(make),
    };
    let lag = EndLag {
        signal,
        by: 0.0,
        model,
    };
    with(|host| host.panes[pane].lag = Some(Box::new(lag)));
    signal
}
