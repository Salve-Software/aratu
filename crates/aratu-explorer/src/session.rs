//! An app that is open, with what was done in it since.

use std::sync::Arc;

use aratu_ui::{Error, Headless};

use crate::conditions::Conditions;
use crate::screen::Screen;
use crate::step::Step;
use crate::watchdog::{Crash, Watchdog, caught};

pub(crate) type Run = Arc<dyn Fn() -> Result<(), Error> + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Way {
    pub(crate) conditions: Conditions,
    pub(crate) has_rested: bool,
    pub(crate) steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Failure {
    NotThere,
    Crash(Crash),
}

pub(crate) struct Session {
    pub(crate) app: Headless,
    pub(crate) way: Way,
    conditions: Conditions,
    run: Run,
    watch: Arc<Watchdog>,
}

impl Way {
    pub(crate) fn under(conditions: Conditions) -> Self {
        Self {
            conditions,
            ..Self::default()
        }
    }

    pub(crate) fn code(&self, run: &str) -> Vec<String> {
        let begin = self.conditions.code_to_begin().into_iter();
        let launch = std::iter::once(format!("let mut app = Headless::launch({run});"));
        let rest = self.conditions.code_of_rest();
        let steps = self.steps.iter().map(|step| step.code(None, run));
        let steps = steps.flat_map(|step| [rest.clone(), step]);
        begin
            .chain(launch)
            .chain(self.conditions.code_to_go_on())
            .chain(steps)
            .collect()
    }

    // The same way, but for the last step, or the launch, which something else happens in.
    pub(crate) fn turned(&self, conditions: Conditions) -> Self {
        let mut way = self.clone();
        match way.steps.len().checked_sub(1) {
            Some(last) => way.steps.insert(last, Step::Turn(conditions)),
            None => way.conditions = conditions,
        }
        way
    }
}

impl From<Crash> for Failure {
    fn from(crash: Crash) -> Self {
        Self::Crash(crash)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _is_wiped_later = caught(|| self.app.kill());
    }
}

impl Session {
    pub(crate) fn launch(
        run: &Run,
        conditions: Conditions,
        watch: &Arc<Watchdog>,
        is_fine: bool,
    ) -> Result<Self, Failure> {
        let way = Way::under(conditions.clone());
        watch.begin(&way);
        conditions.begin();
        let app = caught(|| {
            if is_fine {
                Headless::launch(|| run())
            } else {
                Headless::launch_coarsely(|| run())
            }
        });
        watch.end();
        let app = app?;
        conditions.go_on();
        Ok(Self {
            app,
            way,
            conditions,
            run: Arc::clone(run),
            watch: Arc::clone(watch),
        })
    }

    pub(crate) fn is_late(&self) -> bool {
        self.conditions.is_late()
    }

    pub(crate) fn rest(&mut self) -> Result<(), Failure> {
        self.way.has_rested = true;
        self.watch.begin(&self.way);
        let rested = caught(|| self.conditions.rest(&mut self.app));
        self.watch.end();
        Ok(rested?)
    }

    pub(crate) fn take(&mut self, step: &Step) -> Result<(), Failure> {
        self.way.steps.push(step.clone());
        self.watch.begin(&self.way);
        if let Step::Turn(conditions) = step {
            self.conditions = conditions.clone();
        }
        let done = caught(|| {
            step.perform(&mut self.app, &*self.run)?;
            if step.needs_rest() {
                self.conditions.rest(&mut self.app);
            }
            Some(())
        });
        self.watch.end();
        if done == Ok(None) {
            self.way.steps.pop();
        }
        done?.ok_or(Failure::NotThere)
    }

    pub(crate) fn take_and_write(
        &mut self,
        step: &Step,
        run: &str,
        code: &mut Vec<String>,
    ) -> Result<(), Failure> {
        code.push(step.code(Some(&self.app), run));
        let taken = self.take(step);
        if step.needs_rest() {
            code.push(self.conditions.code_of_rest());
        }
        taken
    }

    pub(crate) fn read(&self) -> Result<Screen, Failure> {
        Ok(caught(|| Screen::of(&self.app))?)
    }

    // Fails with the way as far as it went.
    pub(crate) fn follow(
        run: &Run,
        way: &Way,
        watch: &Arc<Watchdog>,
    ) -> Result<Self, (Failure, Way)> {
        let launched = Self::launch(run, way.conditions.clone(), watch, false);
        let at_once = |failure| (failure, Way::under(way.conditions.clone()));
        let mut session = launched.map_err(at_once)?;
        let mut done = session.rest();
        for step in &way.steps {
            done = done.and_then(|()| session.take(step));
        }
        match done {
            Ok(()) => Ok(session),
            Err(failure) => Err((failure, session.way.clone())),
        }
    }
}
