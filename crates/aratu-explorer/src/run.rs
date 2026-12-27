//! What a test calls.

use std::panic::Location;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use aratu_ui::{Error, Rect};

use crate::exploration::{Exploration, Limit};
use crate::finding::{Finding, Place, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof, Report, name_of_test, write_test};
use crate::session::Run;
use crate::snippet;
use crate::steps::Steps;
use crate::watchdog::Watchdog;

const USUAL_STEPS: Steps = Steps::WhileNew {
    least: 1_500,
    last: 750,
    most: 6_000,
};
const MOST_SECONDS: u64 = 10;
const STACK: usize = 8 << 20;
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Uses an app as somebody who has never seen it, for a few seconds, on small phones, with large text, in
/// the dark and with a server that fails. Ends the test with what is wrong, each with its line.
#[track_caller]
pub fn explore(run: impl Fn() -> Result<(), Error> + Send + Sync + 'static) {
    Explorer::new(run).explore();
}

/// An exploration that takes another time than usual, or leaves something out.
#[must_use = "it begins with `explore`"]
pub struct Explorer {
    run: Run,
    limit: Limit,
    allowed: Vec<(Rule, String)>,
    caller: Place,
}

impl Explorer {
    #[track_caller]
    pub fn new(run: impl Fn() -> Result<(), Error> + Send + Sync + 'static) -> Self {
        Self {
            run: Arc::new(run),
            limit: Limit {
                steps: USUAL_STEPS,
                time: Duration::from_secs(MOST_SECONDS),
                seed: 1,
            },
            allowed: Vec::new(),
            caller: Place::from(Location::caller()),
        }
    }

    /// Goes on for so long, in place of the usual 1,500 steps and those that still find something new.
    pub fn seconds(mut self, seconds: u64) -> Self {
        self.limit.time = Duration::from_secs(seconds);
        self.limit.steps = Steps::Exactly(usize::MAX);
        self
    }

    /// Takes so many steps, if they are done in 10 seconds, or in those that were given before.
    pub fn steps(mut self, steps: usize) -> Self {
        self.limit.steps = Steps::Exactly(steps);
        self
    }

    /// Chooses other things to try than the usual ones. The same seed and steps give the same report.
    pub fn seed(mut self, seed: u64) -> Self {
        self.limit.seed = seed;
        self
    }

    /// Leaves out what a rule says of a file, as in `.allow(Rule::SmallControl, "src/item.rs")`, for what
    /// is meant to be so.
    pub fn allow(mut self, rule: Rule, file: impl Into<String>) -> Self {
        self.allowed.push((rule, file.into()));
        self
    }

    /// Uses the app, and ends the test if something is wrong.
    #[track_caller]
    pub fn explore(self) {
        let report = self.report();
        assert!(report.findings.is_empty(), "{report}");
        println!("{report}");
    }

    /// Uses the app, and returns what is wrong.
    pub fn report(self) -> Report {
        self.watched(&Arc::default())
    }

    // Each panic of the app ends the thread that it was in, and a loop with no end is left alone in its own.
    fn watched(self, watch: &Arc<Watchdog>) -> Report {
        let name = snippet::argument_at(&self.caller).unwrap_or_else(|| "run".into());
        let mut exploration = Exploration::new(
            self.run,
            self.limit,
            (self.caller, name.clone()),
            Arc::clone(watch),
        );
        let report = loop {
            let (sender, receiver) = channel();
            let work = move || {
                let is_over = exploration.go_on();
                let _is_heard = sender.send((exploration, is_over));
            };
            let builder = thread::Builder::new()
                .name("explorer".into())
                .stack_size(STACK);
            let thread = builder.spawn(work).expect("a thread");
            let back = loop {
                match receiver.recv_timeout(watch.longest_step.min(LOOK_EVERY)) {
                    Ok(back) => break Some(back),
                    Err(RecvTimeoutError::Timeout) if watch.is_stuck() => break None,
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        let panic = thread.join().expect_err("it ends with a word");
                        std::panic::resume_unwind(panic);
                    }
                }
            };
            match back {
                None => break stuck(watch, &name),
                Some((back, true)) => break back.last_report(),
                Some((back, false)) => exploration = back,
            }
        };
        let is_allowed = |found: &Found| {
            let place = found.finding.place.as_ref();
            self.allowed.iter().any(|(rule, file)| {
                *rule == found.finding.rule && place.is_some_and(|place| place.file.ends_with(file))
            })
        };
        let mut report = report;
        report.findings.retain(|found| !is_allowed(found));
        report
    }
}

fn stuck(watch: &Watchdog, run: &str) -> Report {
    let (mut report, way) = watch.last();
    let finding = Finding {
        rule: Rule::NeverRests,
        problem: "the app does not come back from a step, and the exploration ended there".into(),
        help: "look for a loop with no end, or a lock, in what the last step calls".into(),
        frame: Rect::default(),
        place: None,
    };
    let test = write_test(name_of_test(finding.rule), &way.code(run), &Proof::Panic);
    let mut found = Found::new(finding, Phone::Usual, way, Proof::Panic);
    found.test = test;
    report.findings.insert(0, found);
    report
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use aratu_ui::{Config, Role, column, row, run, text};

    use super::*;

    static IS_LET_GO: AtomicBool = AtomicBool::new(false);

    fn endless() -> Result<(), Error> {
        run(Config::default(), || {
            let search = || {
                while !IS_LET_GO.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(1));
                }
            };
            let button = row().size(200.0, 48.0).on_tap(search);
            let button = button.accessibility_role(Role::Button);
            column().fill().center().child(button.child(text("Search")))
        })
    }

    #[test]
    fn a_loop_with_no_end_is_told_and_ends_the_exploration() {
        let watch = Arc::new(Watchdog::with_longest_step(Duration::from_millis(300)));
        let report = Explorer::new(endless).steps(1_000).watched(&watch);
        IS_LET_GO.store(true, Ordering::Relaxed);
        let first = report.findings.first().expect("a finding");
        assert_eq!(first.finding.rule, Rule::NeverRests, "{report}");
        assert!(first.test.contains("app.tap(\"Search\");"), "{report}");
    }
}
