//! Mounts, changes and unmounts each scenario of the plan, and reports how long each phase took.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_shell::Tick;
use aratu_ui::after;

use crate::data::Data;
use crate::harness::{Command, Harness, Plan, json_array, json_string};
use crate::screen::{Board, MountedScenario};

const WARM_UP_FRAMES: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Mount,
    Change,
    Restore,
    Unmount,
}

impl Phase {
    fn frames(self) -> u8 {
        match self {
            Self::Unmount => 2,
            Self::Mount | Self::Change | Self::Restore => 1,
        }
    }
}

enum State {
    Idle,
    Waiting {
        phase: Phase,
        frames_left: u8,
    },
    Rendering {
        phase: Phase,
        started: Instant,
        frames_left: u8,
    },
    CoolingDown {
        until: Instant,
    },
}

#[derive(Default)]
struct Samples {
    paint: Vec<f64>,
    layout: Vec<f64>,
    work: Vec<f64>,
}

impl State {
    fn waiting_for(phase: Phase) -> Self {
        Self::Waiting {
            phase,
            frames_left: WARM_UP_FRAMES,
        }
    }
}

struct Case {
    scenario: String,
    size: char,
    data: Rc<Data>,
    iteration: usize,
    samples: [Samples; 4],
}

fn fixture_and_changes(scenario: &str) -> (&str, Option<[&'static str; 2]>) {
    match scenario {
        "relayout-resize" => ("tree-fanout", Some(["shrink", "grow"])),
        "relayout-style" => ("tree-fanout", Some(["restyle", "restore"])),
        "insert-remove" => ("flex-wrap-tiles", Some(["insert", "remove"])),
        fixture => (fixture, None),
    }
}

impl Case {
    fn new(scenario: String, size: char) -> Option<Self> {
        let data = Rc::new(Data::new(fixture_and_changes(&scenario).0, size)?);
        Some(Self {
            scenario,
            size,
            data,
            iteration: 0,
            samples: Default::default(),
        })
    }

    fn report(&self, app: &str) -> String {
        let [change, restore] = match fixture_and_changes(&self.scenario).1 {
            Some(names) => names.map(Some),
            None => [None, None],
        };
        let names = [Some("mount"), change, restore, Some("unmount")];
        let mut paint_times = Vec::new();
        let mut stage_times = Vec::new();
        for (name, samples) in names.into_iter().zip(&self.samples) {
            let Some(name) = name else { continue };
            paint_times.push(format!("\"{name}\":{}", json_array(&samples.paint)));
            if name != "unmount" {
                stage_times.push(format!("\"{name}.layout\":{}", json_array(&samples.layout)));
                stage_times.push(format!("\"{name}.work\":{}", json_array(&samples.work)));
            }
        }
        format!(
            "\"app\":{},\"scenario\":{},\"size\":\"{}\",\"fixtureHash\":\"{}\",\
             \"samples\":{{{}}},\"phases\":{{{}}}",
            json_string(app),
            json_string(&self.scenario),
            self.size,
            self.data.fingerprint(),
            paint_times.join(","),
            stage_times.join(","),
        )
    }
}

pub(crate) struct Driver {
    board: Board,
    harness: Option<(Harness, Plan)>,
    started: Instant,
    next_case: usize,
    case: Option<Case>,
    mounts: u32,
    state: State,
}

impl Driver {
    pub(crate) fn new(board: Board) -> Self {
        Self {
            board,
            harness: None,
            started: Instant::now(),
            next_case: 0,
            case: None,
            mounts: 0,
            state: State::Idle,
        }
    }

    fn set_status(&self, status: String) {
        println!("XPLATBENCH {status}");
        self.board.status.set(format!("aratu · {status}"));
    }

    pub(crate) fn open(&mut self, link: &str) {
        match Command::parse(link) {
            Some(Command::Run { host, run }) => self.run(Harness::new(host, run)),
            Some(Command::Show { scenario, size }) => match Case::new(scenario, size) {
                Some(case) => {
                    self.set_status(format!("{}/{size}", case.scenario));
                    self.case = Some(case);
                    self.perform(Phase::Mount);
                }
                None => self.set_status("unknown scenario".to_owned()),
            },
            None => {}
        }
    }

    fn run(&mut self, harness: Harness) {
        let platform = std::env::consts::OS;
        let version = env!("CARGO_PKG_VERSION");
        let plan = harness.plan().and_then(|plan| {
            let greeting = format!(
                "\"app\":{},\"platform\":\"{platform}\",\
                 \"framework\":{{\"aratu\":\"{version}\"}},\"startedAt\":0",
                json_string(&plan.app),
            );
            let sent = harness.post("/hello", &greeting);
            sent.map(|()| plan).map_err(|error| error.to_string())
        });
        match plan {
            Ok(plan) => {
                self.started = Instant::now();
                self.next_case = 0;
                self.harness = Some((harness, plan));
                self.start_next_case();
            }
            Err(error) => self.set_status(format!("failed: {error}")),
        }
    }

    fn start_next_case(&mut self) {
        let Some((harness, plan)) = &self.harness else {
            return;
        };
        let Some((scenario, size)) = plan.cases.get(self.next_case).cloned() else {
            let elapsed = self.started.elapsed().as_secs_f64() * 1e3;
            let app = json_string(&plan.app);
            let fields = format!("\"app\":{app},\"ok\":true,\"durationMs\":{elapsed:.1}");
            let status = match harness.post("/done", &fields) {
                Ok(()) => "done".to_owned(),
                Err(error) => format!("failed: {error}"),
            };
            self.harness = None;
            self.state = State::Idle;
            return self.set_status(status);
        };
        self.next_case += 1;
        let count = plan.cases.len();
        self.set_status(format!("{}/{count} {scenario}/{size}", self.next_case));
        self.case = Case::new(scenario, size);
        match self.case {
            Some(_) => self.state = State::waiting_for(Phase::Mount),
            None => self.start_next_case(),
        }
    }

    fn perform(&mut self, phase: Phase) {
        let Some(case) = &self.case else { return };
        match phase {
            Phase::Mount => {
                self.mounts += 1;
                self.board.is_changed.set(false);
                self.board.scenario.set(Some(Rc::new(MountedScenario {
                    name: case.scenario.clone(),
                    data: Rc::clone(&case.data),
                    id: self.mounts,
                })));
            }
            Phase::Change => self.board.is_changed.set(true),
            Phase::Restore => self.board.is_changed.set(false),
            Phase::Unmount => self.board.scenario.set(None),
        }
    }

    fn record(&mut self, phase: Phase, paint: Duration, tick: Tick) {
        let (Some(case), Some((harness, plan))) = (&mut self.case, &self.harness) else {
            self.state = State::Idle;
            return;
        };
        if case.iteration >= plan.warmup {
            let ms = |time: Duration| time.as_secs_f64() * 1e3;
            let samples = &mut case.samples[phase as usize];
            samples.paint.push(ms(paint));
            if let Some(frame) = tick.previous {
                samples.layout.push(ms(frame.update));
                samples.work.push(ms(frame.work()));
            }
        }
        let next = match phase {
            Phase::Mount if fixture_and_changes(&case.scenario).1.is_some() => Phase::Change,
            Phase::Mount | Phase::Restore => Phase::Unmount,
            Phase::Change => Phase::Restore,
            Phase::Unmount => {
                case.iteration += 1;
                self.state = State::CoolingDown {
                    until: Instant::now() + plan.cooldown,
                };
                after(plan.cooldown, || {});
                if case.iteration == plan.warmup + plan.iterations {
                    let sent = harness.post("/case", &case.report(&plan.app));
                    match sent {
                        Ok(()) => self.start_next_case(),
                        Err(error) => self.set_status(format!("failed: {error}")),
                    }
                }
                return;
            }
        };
        self.state = State::Waiting {
            phase: next,
            frames_left: 1,
        };
    }

    pub(crate) fn frame(&mut self, tick: Tick) -> bool {
        let now = Instant::now();
        match &mut self.state {
            State::Idle => return false,
            State::CoolingDown { until } if now < *until => return false,
            State::CoolingDown { .. } => self.state = State::waiting_for(Phase::Mount),
            State::Waiting { frames_left, .. } if *frames_left > 1 => *frames_left -= 1,
            State::Waiting { phase, .. } => {
                let phase = *phase;
                self.perform(phase);
                self.state = State::Rendering {
                    phase,
                    started: now,
                    frames_left: phase.frames(),
                };
            }
            State::Rendering { frames_left, .. } if *frames_left > 1 => *frames_left -= 1,
            State::Rendering { phase, started, .. } => {
                let (phase, paint) = (*phase, now - *started);
                self.record(phase, paint, tick);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_has_the_samples_of_each_phase() {
        let mut case = Case::new("relayout-resize".to_owned(), 'S').expect("a scenario");
        let elapsed = |paint: &[f64], layout: &[f64]| Samples {
            paint: paint.to_vec(),
            layout: layout.to_vec(),
            work: Vec::new(),
        };
        case.samples = [
            elapsed(&[8.0], &[1.0]),
            elapsed(&[2.0, 3.5], &[]),
            elapsed(&[], &[]),
            elapsed(&[4.0], &[0.5]),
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
