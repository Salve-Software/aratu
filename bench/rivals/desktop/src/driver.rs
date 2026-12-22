//! Takes the screen through what the runner measures, one step after another.

use std::collections::VecDeque;
use std::time::Duration;

use aratu_ui::{AppState, after, app_state};

use crate::protocol::{Mode, Reporter, Settings, array, now};
use crate::screen::{Board, ROW, VIEWPORT};

const SETTLE: Duration = Duration::from_millis(500);

/// A thing to do; each starts in the frame where the one before it ended.
enum Step {
    Wait(Duration),
    Tell(&'static str),
    Scroll,
    Update,
    Mount,
    Unmount,
    SaveMounts,
    Quit,
}

/// What goes on from one frame to the next.
enum Doing {
    Opening { drawn: bool },
    Next,
    Waiting(u64),
    Scrolling(Run),
    Updating(Run),
    Toggling { since: u64 },
}

/// Frames in a row: when they started, the time between them, and the rows that were missing.
#[derive(Default)]
struct Run {
    started: u64,
    last: u64,
    frames: u64,
    gaps: Vec<f64>,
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
    fn over(length: Duration) -> Self {
        Self {
            gaps: Vec::with_capacity((length.as_secs_f64() * 125.0) as usize),
            ..Self::default()
        }
    }

    /// Notes a frame that starts `at`; returns the seconds since the first one.
    fn frame(&mut self, at: u64) -> f64 {
        match self.frames {
            0 => self.started = at,
            _ => self.gaps.push(milliseconds(at - self.last)),
        }
        self.last = at;
        self.frames += 1;
        milliseconds(at - self.started) / 1e3
    }

    /// Counts the rows that should have been there in the frame before this one.
    fn check(&mut self, board: &Board, rows: usize) {
        let first = (self.offset / f64::from(ROW)) as usize;
        let last = ((self.offset + f64::from(VIEWPORT) - 1.0) / f64::from(ROW)) as usize;
        let missing = board.missing(first..last.min(rows - 1) + 1);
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
    doing: Doing,
    mounts: [Vec<f64>; 2],
}

fn steps(settings: &Settings) -> VecDeque<Step> {
    let mut steps = VecDeque::new();
    match settings.mode {
        Mode::Interactive => {}
        Mode::Startup => steps.push_back(Step::Wait(settings.hold)),
        Mode::Scroll => steps.extend([Step::Wait(SETTLE), Step::Scroll]),
        Mode::Update => steps.extend([Step::Wait(SETTLE), Step::Update]),
        Mode::Lifecycle => steps.extend([
            Step::Wait(settings.warmup),
            Step::Tell("mem_baseline_ready"),
            Step::Wait(Duration::from_millis(300)),
            Step::Tell("idle_start"),
            Step::Wait(settings.idle),
            Step::Tell("idle_end"),
            Step::Scroll,
            Step::Wait(settings.cooldown),
            Step::Tell("mem_cooldown_ready"),
            Step::Wait(Duration::from_millis(400)),
        ]),
        Mode::Mount => {
            steps.push_back(Step::Wait(SETTLE));
            for _ in 0..settings.mounts {
                let pause = || Step::Wait(settings.pause);
                steps.extend([Step::Mount, pause(), Step::Unmount, pause()]);
            }
            steps.push_back(Step::SaveMounts);
        }
    }
    if settings.mode != Mode::Interactive {
        steps.extend([Step::Tell("done"), Step::Quit]);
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
            doing: Doing::Opening { drawn: false },
            mounts: [Vec::new(), Vec::new()],
        }
    }

    /// Runs before each frame; `true` when the next one is to follow it at once.
    pub(crate) fn frame(&mut self) -> bool {
        let at = now();
        match &mut self.doing {
            Doing::Opening {
                drawn: drawn @ false,
            } => {
                *drawn = true;
                return true;
            }
            Doing::Opening { .. } => {
                let title = &self.first_title;
                let rows = self.rows;
                let visible = (VIEWPORT / ROW).ceil();
                let fields = format!(
                    "\"row_count\":{rows},\"visible_rows\":{visible},\"row0_title\":\"{title}\""
                );
                self.reporter.tell("first_frame", at, &fields);
            }
            Doing::Next => {}
            Doing::Waiting(until) if at < *until => return false,
            Doing::Waiting(_) => {}
            Doing::Toggling { since } => {
                let taken = milliseconds(at - *since);
                let mounted = self.board.mounted.get_untracked();
                self.mounts[usize::from(!mounted)].push(taken);
            }
            Doing::Scrolling(run) => {
                if run.frames > 0 {
                    run.check(&self.board, self.rows);
                }
                let elapsed = run.frame(at);
                let longest = f64::from(ROW) * self.rows as f64 - f64::from(VIEWPORT);
                let length = self.settings.scroll.as_secs_f64();
                let target = (length * self.settings.speed).min(longest);
                run.offset = (elapsed * self.settings.speed).min(target);
                self.board.scrolled.set(run.offset);
                let burnt = now() + self.settings.burn.as_nanos() as u64;
                while !self.settings.burn.is_zero() && now() < burnt {}
                if elapsed < length {
                    return true;
                }
                self.scrolled(target);
            }
            Doing::Updating(run) => {
                let elapsed = run.frame(at);
                self.board.counter.update(|counter| *counter += 1);
                if elapsed < self.settings.update.as_secs_f64() {
                    return true;
                }
                self.updated();
            }
        }
        self.advance()
    }

    fn scrolled(&mut self, target: f64) {
        let Doing::Scrolling(run) = std::mem::replace(&mut self.doing, Doing::Next) else {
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
        let told = format!("{fields},\"occluded\":{occluded}");
        self.reporter.tell("scroll_end", end, &told);
        let gaps = array(&run.gaps);
        let saved = format!("\"mode\":\"scroll\",\"scroll_intervals_ms\":{gaps},{fields}");
        self.reporter.save(&saved);
    }

    fn updated(&mut self) {
        let Doing::Updating(run) = std::mem::replace(&mut self.doing, Doing::Next) else {
            return;
        };
        let end = now();
        let duration = milliseconds(end - run.started);
        let fields = format!("\"updates\":{},\"duration_ms\":{duration}", run.frames);
        let occluded = is_occluded();
        let told = format!("{fields},\"occluded\":{occluded}");
        self.reporter.tell("update_end", end, &told);
        let gaps = array(&run.gaps);
        let saved = format!("\"mode\":\"update\",\"update_intervals_ms\":{gaps},{fields}");
        self.reporter.save(&saved);
    }

    /// Starts the steps that follow, up to one that takes time; `true` when it needs frames.
    fn advance(&mut self) -> bool {
        self.doing = Doing::Next;
        while let Some(step) = self.steps.pop_front() {
            match step {
                Step::Wait(time) => {
                    self.doing = Doing::Waiting(now() + time.as_nanos() as u64);
                    after(time, || {});
                    return false;
                }
                Step::Tell(event) => self.reporter.tell(event, now(), ""),
                Step::Scroll => {
                    let target = self.settings.scroll.as_secs_f64() * self.settings.speed;
                    let fields = format!("\"target_distance\":{target}");
                    self.reporter.tell("scroll_start", now(), &fields);
                    self.doing = Doing::Scrolling(Run::over(self.settings.scroll));
                    return true;
                }
                Step::Update => {
                    self.reporter.tell("update_start", now(), "");
                    self.doing = Doing::Updating(Run::over(self.settings.update));
                    return true;
                }
                Step::Mount | Step::Unmount => {
                    self.doing = Doing::Toggling { since: now() };
                    self.board.toggle();
                    return true;
                }
                Step::SaveMounts => {
                    let reps = self.settings.mounts;
                    let [mounts, unmounts] = self.mounts.each_ref().map(|taken| array(taken));
                    self.reporter.save(&format!(
                        "\"mode\":\"mount\",\"reps\":{reps},\"mount_ms\":{mounts},\
                         \"unmount_ms\":{unmounts}"
                    ));
                    let fields = format!("\"reps\":{reps}");
                    self.reporter.tell("mount_done", now(), &fields);
                }
                Step::Quit => std::process::exit(0),
            }
        }
        false
    }
}
