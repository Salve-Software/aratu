//! Mounts, changes and unmounts every scenario of a plan, and tells the harness what each took.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_shell::Tick;
use aratu_ui::after;

use crate::data::Data;
use crate::harness::{Command, Harness, Plan, array, quoted};
use crate::screen::{Board, Shown};

/// Frames until the display sets the pace again: after a pause the first ones do not wait for it.
const RUN_UP: u8 = 4;

/// One thing whose time is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Mount,
    Change,
    Restore,
    Unmount,
}

impl Act {
    /// The frames after it before it counts as done, as in the suite's other apps.
    fn frames(self) -> u8 {
        match self {
            Self::Unmount => 2,
            Self::Mount | Self::Change | Self::Restore => 1,
        }
    }
}

/// What goes on from one frame to the next.
enum Doing {
    Nothing,
    Aligning { act: Act, left: u8 },
    Painting { act: Act, since: Instant, left: u8 },
    Cooling { until: Instant },
}

/// What one act took, in milliseconds: until the next frame, laying out alone, and all its work.
#[derive(Default)]
struct Taken {
    painted: Vec<f64>,
    layout: Vec<f64>,
    work: Vec<f64>,
}

impl Doing {
    fn up_to(act: Act) -> Self {
        Self::Aligning { act, left: RUN_UP }
    }
}

/// A scenario being measured, and what each act took in every iteration.
struct Case {
    scenario: String,
    size: char,
    data: Rc<Data>,
    iteration: usize,
    taken: [Taken; 4],
}

/// The fixture a scenario shows, and what the suite calls its change and the way back.
fn plot(scenario: &str) -> (&str, Option<[&'static str; 2]>) {
    match scenario {
        "relayout-resize" => ("tree-fanout", Some(["shrink", "grow"])),
        "relayout-style" => ("tree-fanout", Some(["restyle", "restore"])),
        "insert-remove" => ("flex-wrap-tiles", Some(["insert", "remove"])),
        fixture => (fixture, None),
    }
}

impl Case {
    fn of(scenario: String, size: char) -> Option<Self> {
        let data = Rc::new(Data::of(plot(&scenario).0, size)?);
        Some(Self {
            scenario,
            size,
            data,
            iteration: 0,
            taken: Default::default(),
        })
    }

    /// What the harness is told of it, as the fields of a JSON object.
    fn report(&self, app: &str) -> String {
        let [there, back] = match plot(&self.scenario).1 {
            Some(names) => names.map(Some),
            None => [None, None],
        };
        let names = [Some("mount"), there, back, Some("unmount")];
        let (mut samples, mut phases) = (Vec::new(), Vec::new());
        for (name, taken) in names.into_iter().zip(&self.taken) {
            let Some(name) = name else { continue };
            samples.push(format!("\"{name}\":{}", array(&taken.painted)));
            if name != "unmount" {
                phases.push(format!("\"{name}.layout\":{}", array(&taken.layout)));
                phases.push(format!("\"{name}.work\":{}", array(&taken.work)));
            }
        }
        format!(
            "\"app\":{},\"scenario\":{},\"size\":\"{}\",\"fixtureHash\":\"{}\",\
             \"samples\":{{{}}},\"phases\":{{{}}}",
            quoted(app),
            quoted(&self.scenario),
            self.size,
            self.data.fingerprint(),
            samples.join(","),
            phases.join(","),
        )
    }
}

pub(crate) struct Driver {
    board: Board,
    harness: Option<(Harness, Plan)>,
    started: Instant,
    next: usize,
    case: Option<Case>,
    mounts: u32,
    doing: Doing,
}

impl Driver {
    pub(crate) fn new(board: Board) -> Self {
        Self {
            board,
            harness: None,
            started: Instant::now(),
            next: 0,
            case: None,
            mounts: 0,
            doing: Doing::Nothing,
        }
    }

    fn say(&self, status: String) {
        println!("XPLATBENCH {status}");
        self.board.status.set(format!("aratu · {status}"));
    }

    /// Does what a link asks: runs the harness's plan, or shows a scenario.
    pub(crate) fn open(&mut self, link: &str) {
        match Command::of(link) {
            Some(Command::Run { host, run }) => self.run(Harness::new(host, run)),
            Some(Command::Show { scenario, size }) => match Case::of(scenario, size) {
                Some(case) => {
                    self.say(format!("{}/{size}", case.scenario));
                    self.case = Some(case);
                    self.perform(Act::Mount);
                }
                None => self.say("no such scenario".to_owned()),
            },
            None => {}
        }
    }

    fn run(&mut self, harness: Harness) {
        let platform = std::env::consts::OS;
        let version = env!("CARGO_PKG_VERSION");
        let plan = harness.plan().and_then(|plan| {
            let hello = format!(
                "\"app\":{},\"platform\":\"{platform}\",\
                 \"framework\":{{\"aratu\":\"{version}\"}},\"startedAt\":0",
                quoted(&plan.app),
            );
            let told = harness.tell("/hello", &hello);
            told.map(|()| plan).map_err(|error| error.to_string())
        });
        match plan {
            Ok(plan) => {
                self.started = Instant::now();
                self.next = 0;
                self.harness = Some((harness, plan));
                self.take_case();
            }
            Err(problem) => self.say(format!("failed: {problem}")),
        }
    }

    /// Gets the next scenario of the plan ready, or tells the harness that there are no more.
    fn take_case(&mut self) {
        let Some((harness, plan)) = &self.harness else {
            return;
        };
        let Some((scenario, size)) = plan.cases.get(self.next).cloned() else {
            let took = self.started.elapsed().as_secs_f64() * 1e3;
            let app = quoted(&plan.app);
            let fields = format!("\"app\":{app},\"ok\":true,\"durationMs\":{took:.1}");
            let status = match harness.tell("/done", &fields) {
                Ok(()) => "done".to_owned(),
                Err(error) => format!("failed: {error}"),
            };
            self.harness = None;
            self.doing = Doing::Nothing;
            return self.say(status);
        };
        self.next += 1;
        let (at, count) = (self.next, plan.cases.len());
        self.say(format!("{at}/{count} {scenario}/{size}"));
        self.case = Case::of(scenario, size);
        match self.case {
            Some(_) => self.doing = Doing::up_to(Act::Mount),
            None => self.take_case(),
        }
    }

    fn perform(&mut self, act: Act) {
        let Some(case) = &self.case else { return };
        match act {
            Act::Mount => {
                self.mounts += 1;
                self.board.is_changed.set(false);
                self.board.shown.set(Some(Rc::new(Shown {
                    scenario: case.scenario.clone(),
                    data: Rc::clone(&case.data),
                    number: self.mounts,
                })));
            }
            Act::Change => self.board.is_changed.set(true),
            Act::Restore => self.board.is_changed.set(false),
            Act::Unmount => self.board.shown.set(None),
        }
    }

    /// Notes what `act` took and goes on to what follows it.
    fn finish(&mut self, act: Act, painted: Duration, tick: Tick) {
        let (Some(case), Some((harness, plan))) = (&mut self.case, &self.harness) else {
            self.doing = Doing::Nothing;
            return;
        };
        if case.iteration >= plan.warmup {
            let ms = |time: Duration| time.as_secs_f64() * 1e3;
            let taken = &mut case.taken[act as usize];
            taken.painted.push(ms(painted));
            if let Some(frame) = tick.previous {
                taken.layout.push(ms(frame.update));
                taken.work.push(ms(frame.work()));
            }
        }
        let next = match act {
            Act::Mount if plot(&case.scenario).1.is_some() => Act::Change,
            Act::Mount | Act::Restore => Act::Unmount,
            Act::Change => Act::Restore,
            Act::Unmount => {
                case.iteration += 1;
                self.doing = Doing::Cooling {
                    until: Instant::now() + plan.cooldown,
                };
                after(plan.cooldown, || {});
                if case.iteration == plan.warmup + plan.iterations {
                    let told = harness.tell("/case", &case.report(&plan.app));
                    match told {
                        Ok(()) => self.take_case(),
                        Err(error) => self.say(format!("failed: {error}")),
                    }
                }
                return;
            }
        };
        self.doing = Doing::Aligning { act: next, left: 1 };
    }

    /// Runs before each frame; `true` when the next one is to follow it.
    pub(crate) fn frame(&mut self, tick: Tick) -> bool {
        let now = Instant::now();
        match &mut self.doing {
            Doing::Nothing => return false,
            Doing::Cooling { until } if now < *until => return false,
            Doing::Cooling { .. } => self.doing = Doing::up_to(Act::Mount),
            Doing::Aligning { left, .. } if *left > 1 => *left -= 1,
            Doing::Aligning { act, .. } => {
                let act = *act;
                self.perform(act);
                self.doing = Doing::Painting {
                    act,
                    since: now,
                    left: act.frames(),
                };
            }
            Doing::Painting { left, .. } if *left > 1 => *left -= 1,
            Doing::Painting { act, since, .. } => {
                let (act, painted) = (*act, now - *since);
                self.finish(act, painted, tick);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_names_what_was_measured() {
        let mut case = Case::of("relayout-resize".to_owned(), 'S').expect("a scenario");
        let took = |painted: &[f64], layout: &[f64]| Taken {
            painted: painted.to_vec(),
            layout: layout.to_vec(),
            work: Vec::new(),
        };
        case.taken = [
            took(&[8.0], &[1.0]),
            took(&[2.0, 3.5], &[]),
            took(&[], &[]),
            took(&[4.0], &[0.5]),
        ];
        assert_eq!(
            case.report("aratu"),
            "\"app\":\"aratu\",\"scenario\":\"relayout-resize\",\"size\":\"S\",\
             \"fixtureHash\":\"633cc86c\",\"samples\":{\"mount\":[8.0000],\
             \"shrink\":[2.0000,3.5000],\"grow\":[],\"unmount\":[4.0000]},\
             \"phases\":{\"mount.layout\":[1.0000],\"mount.work\":[],\"shrink.layout\":[],\
             \"shrink.work\":[],\"grow.layout\":[],\"grow.work\":[]}"
        );
    }
}
