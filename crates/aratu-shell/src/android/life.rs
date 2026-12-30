//! The life of an activity, and of the app in it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use aratu_android::{ActivityEvent, Bridge, ThreadRole};

use super::Runner;
use crate::stats::Report;
use crate::{App, AppState, Error, Input, View};

pub(super) type Outcome = Result<Report, Error>;

pub(super) struct Life {
    pub(super) has_started: bool,
    pub(super) goes_on: bool,
    state: AppState,
    failure: Option<Error>,
    outcome: Rc<Cell<Option<Outcome>>>,
}

impl Life {
    pub(super) fn new() -> Self {
        Self {
            has_started: false,
            goes_on: true,
            state: AppState::default(),
            failure: None,
            outcome: Rc::default(),
        }
    }

    pub(super) fn outcome(&self) -> Rc<Cell<Option<Outcome>>> {
        Rc::clone(&self.outcome)
    }

    pub(super) fn fail(&mut self, error: Error) {
        self.failure = Some(error);
        self.goes_on = false;
    }
}

// As the system does with the main thread.
pub(super) fn take_role_of_thread(bridge: &Bridge, state: AppState) {
    let is_any_in_sight = bridge.set_in_sight(state != AppState::Hidden);
    if bridge.is_on_main_thread() {
        return;
    }
    let role = if is_any_in_sight {
        ThreadRole::Draws
    } else {
        ThreadRole::Works
    };
    role.take();
}

// There `run` has returned long before.
fn tell_outcome(outcome: Outcome) {
    match outcome {
        Ok(report) => println!("{}", report.to_json()),
        Err(error) => eprintln!("aratu: {error}"),
    }
}

impl<A: App> Runner<A> {
    pub(super) fn handle_activity_event(&mut self, event: ActivityEvent) {
        let state = match event {
            ActivityEvent::Resumed => AppState::Active,
            ActivityEvent::Started | ActivityEvent::Paused => AppState::Inactive,
            ActivityEvent::Stopped => AppState::Hidden,
            ActivityEvent::StateNeeded => return self.save_state(),
            ActivityEvent::Destroyed => {
                self.life.goes_on = false;
                return;
            }
        };
        take_role_of_thread(&self.bridge, state);
        self.life.state = state;
        self.dispatch(Input::AppState(state));
    }

    fn save_state(&mut self) {
        let saved = if self.life.has_started {
            self.session.save_state()
        } else {
            self.bridge.saved_state().unwrap_or_default()
        };
        self.bridge.save_state(saved);
    }

    pub(super) fn draw_while_the_window_is_made(&mut self) {
        let Some((size, insets)) = self.bridge.expected_window() else {
            return;
        };
        self.place.insets = Some(insets);
        if size.contains(&0) || !self.painter.await_window(size) {
            return;
        }
        let view = self.view(size);
        self.start(view);
        self.draw_in(view);
    }

    pub(super) fn start(&mut self, view: View) {
        self.place.keep_view(Some(view));
        if !std::mem::replace(&mut self.life.has_started, true) {
            self.session.set_preferences(self.place.preferences());
            if self.life.state != AppState::default() {
                let state = Input::AppState(self.life.state);
                self.session.input(view, state, Instant::now());
            }
            self.session.start(view);
        }
    }

    pub(super) fn end_session(&mut self) {
        let report = self.session.report();
        self.session.end();
        let outcome = self.life.failure.take().map_or(Ok(report), Err);
        let is_limited = self.session.config().max_frames.is_some();
        if self.bridge.has_own_thread() {
            self.life.outcome.set(Some(outcome));
        } else if is_limited || outcome.is_err() {
            tell_outcome(outcome);
        }
    }
}
