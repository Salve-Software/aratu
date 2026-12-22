//! Runs the steps that the runner measures.

use std::collections::VecDeque;
use std::time::Duration;

use aratu_ui::{AppState, after, app_state};

use crate::protocol::{Mode, Reporter, Settings, array, now};
use crate::screen::{Board, ROW, VIEWPORT};

const SETTLE_TIME: Duration = Duration::from_millis(500);

enum Step {
    Wait(Duration),
    Report(&'static str),
    Scroll,
    Update,
    Mount,
    Unmount,
    SaveMounts,
    Quit,
}

enum State {
    Opening { drawn: bool },
    Next,
    Waiting(u64),
    Scrolling(Run),
    Updating(Run),
    Toggling { since: u64 },
}

#[derive(Default)]
struct Run {
    started: u64,
    last: u64,
    frames: u64,
    intervals: Vec<f64>,
    offset: f64,
    blank_frames: u64,
    blanks: usize,
}

fn milliseconds(nanoseconds: u64) -> f64 {
    nanoseconds as f64 / 1e6
}

fn is_occluded() -> bool {
    app_state() == AppState::Hidden
}

impl Run {
    fn lasting(length: Duration) -> Self {
        Self {
            intervals: Vec::with_capacity((length.as_secs_f64() * 125.0) as usize),
            ..Self::default()
        }
    }

    fn add_frame(&mut self, at: u64) -> f64 {
        match self.frames {
            0 => self.started = at,
            _ => self.intervals.push(milliseconds(at - self.last)),
        }
        self.last = at;
        self.frames += 1;
        milliseconds(at - self.started) / 1e3
    }

    fn count_blank_rows(&mut self, board: &Board, rows: usize) {
        let first = (self.offset / f64::from(ROW)) as usize;
        let last = ((self.offset + f64::from(VIEWPORT) - 1.0) / f64::from(ROW)) as usize;
        let missing = board.unmounted_count(first..last.min(rows - 1) + 1);
        self.blanks += missing;
        self.blank_frames += u64::from(missing > 0);
    }
}

pub(crate) struct Driver {
    settings: Settings,
    reporter: Reporter,
    board: Board,
    first_title: String,
    rows: usize,
    steps: VecDeque<Step>,
    state: State,
    mounts: [Vec<f64>; 2],
}

fn steps(settings: &Settings) -> VecDeque<Step> {
    let mut steps = VecDeque::new();
    match settings.mode {
        Mode::Interactive => {}
        Mode::Startup => steps.push_back(Step::Wait(settings.hold)),
        Mode::Scroll => steps.extend([Step::Wait(SETTLE_TIME), Step::Scroll]),
        Mode::Update => steps.extend([Step::Wait(SETTLE_TIME), Step::Update]),
        Mode::Lifecycle => steps.extend([
            Step::Wait(settings.warmup),
            Step::Report("mem_baseline_ready"),
            Step::Wait(Duration::from_millis(300)),
            Step::Report("idle_start"),
            Step::Wait(settings.idle),
            Step::Report("idle_end"),
            Step::Scroll,
            Step::Wait(settings.cooldown),
            Step::Report("mem_cooldown_ready"),
            Step::Wait(Duration::from_millis(400)),
        ]),
        Mode::Mount => {
            steps.push_back(Step::Wait(SETTLE_TIME));
            for _ in 0..settings.mounts {
                let pause = || Step::Wait(settings.pause);
                steps.extend([Step::Mount, pause(), Step::Unmount, pause()]);
            }
            steps.push_back(Step::SaveMounts);
        }
    }
    if settings.mode != Mode::Interactive {
        steps.extend([Step::Report("done"), Step::Quit]);
    }
    steps
}

impl Driver {
    pub(crate) fn new(
        settings: Settings,
        reporter: Reporter,
        board: Board,
        first_title: String,
        rows: usize,
    ) -> Self {
        Self {
            steps: steps(&settings),
            settings,
            reporter,
            board,
            first_title,
            rows,
            state: State::Opening { drawn: false },
            mounts: [Vec::new(), Vec::new()],
        }
    }

    pub(crate) fn frame(&mut self) -> bool {
        let at = now();
        match &mut self.state {
            State::Opening {
                drawn: drawn @ false,
            } => {
                *drawn = true;
                return true;
            }
            State::Opening { .. } => {
                let title = &self.first_title;
                let rows = self.rows;
                let visible = (VIEWPORT / ROW).ceil();
                let fields = format!(
                    "\"row_count\":{rows},\"visible_rows\":{visible},\"row0_title\":\"{title}\""
                );
                self.reporter.event("first_frame", at, &fields);
            }
            State::Next => {}
            State::Waiting(until) if at < *until => return false,
            State::Waiting(_) => {}
            State::Toggling { since } => {
                let elapsed_ms = milliseconds(at - *since);
                let mounted = self.board.mounted.get_untracked();
                self.mounts[usize::from(!mounted)].push(elapsed_ms);
            }
            State::Scrolling(run) => {
                if run.frames > 0 {
                    run.count_blank_rows(&self.board, self.rows);
                }
                let elapsed = run.add_frame(at);
                let max_offset = f64::from(ROW) * self.rows as f64 - f64::from(VIEWPORT);
                let length = self.settings.scroll.as_secs_f64();
                let target = (length * self.settings.speed).min(max_offset);
                run.offset = (elapsed * self.settings.speed).min(target);
                self.board.position.set(run.offset);
                let busy_until = now() + self.settings.burn.as_nanos() as u64;
                while !self.settings.burn.is_zero() && now() < busy_until {}
                if elapsed < length {
                    return true;
                }
                self.finish_scroll(target);
            }
            State::Updating(run) => {
                let elapsed = run.add_frame(at);
                self.board.counter.update(|counter| *counter += 1);
                if elapsed < self.settings.update.as_secs_f64() {
                    return true;
                }
                self.finish_update();
            }
        }
        self.advance()
    }

    fn finish_scroll(&mut self, target: f64) {
        let State::Scrolling(run) = std::mem::replace(&mut self.state, State::Next) else {
            return;
        };
        let end = now();
        let fields = format!(
            "\"frames\":{},\"final_offset\":{},\"target_distance\":{target},\
             \"blank_rows_supported\":true,\"blank_row_frames\":{},\"total_blank_slots\":{},\
             \"duration_ms\":{}",
            run.frames,
            run.offset,
            run.blank_frames,
            run.blanks,
            milliseconds(end - run.started),
        );
        let occluded = is_occluded();
        let fields_with_visibility = format!("{fields},\"occluded\":{occluded}");
        self.reporter
            .event("scroll_end", end, &fields_with_visibility);
        let intervals = array(&run.intervals);
        let saved = format!("\"mode\":\"scroll\",\"scroll_intervals_ms\":{intervals},{fields}");
        self.reporter.save(&saved);
    }

    fn finish_update(&mut self) {
        let State::Updating(run) = std::mem::replace(&mut self.state, State::Next) else {
            return;
        };
        let end = now();
        let duration = milliseconds(end - run.started);
        let fields = format!("\"updates\":{},\"duration_ms\":{duration}", run.frames);
        let occluded = is_occluded();
        let fields_with_visibility = format!("{fields},\"occluded\":{occluded}");
        self.reporter
            .event("update_end", end, &fields_with_visibility);
        let intervals = array(&run.intervals);
        let saved = format!("\"mode\":\"update\",\"update_intervals_ms\":{intervals},{fields}");
        self.reporter.save(&saved);
    }

    fn advance(&mut self) -> bool {
        self.state = State::Next;
        while let Some(step) = self.steps.pop_front() {
            match step {
                Step::Wait(time) => {
                    self.state = State::Waiting(now() + time.as_nanos() as u64);
                    after(time, || {});
                    return false;
                }
                Step::Report(event) => self.reporter.event(event, now(), ""),
                Step::Scroll => {
                    let target = self.settings.scroll.as_secs_f64() * self.settings.speed;
                    let fields = format!("\"target_distance\":{target}");
                    self.reporter.event("scroll_start", now(), &fields);
                    self.state = State::Scrolling(Run::lasting(self.settings.scroll));
                    return true;
                }
                Step::Update => {
                    self.reporter.event("update_start", now(), "");
                    self.state = State::Updating(Run::lasting(self.settings.update));
                    return true;
                }
                Step::Mount | Step::Unmount => {
                    self.state = State::Toggling { since: now() };
                    self.board.toggle();
                    return true;
                }
                Step::SaveMounts => {
                    let reps = self.settings.mounts;
                    let [mounts, unmounts] =
                        self.mounts.each_ref().map(|elapsed_ms| array(elapsed_ms));
                    self.reporter.save(&format!(
                        "\"mode\":\"mount\",\"reps\":{reps},\"mount_ms\":{mounts},\
                         \"unmount_ms\":{unmounts}"
                    ));
                    let fields = format!("\"reps\":{reps}");
                    self.reporter.event("mount_done", now(), &fields);
                }
                Step::Quit => std::process::exit(0),
            }
        }
        false
    }
}
