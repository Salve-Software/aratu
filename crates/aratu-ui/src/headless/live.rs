//! A phone for tests of what is taped, which runs an app in real time on this thread.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[cfg(test)]
use aratu_shell::AccessAction;
use aratu_shell::driver::Driver;
use aratu_shell::{AppState, Appearance, Error, Input, Insets, Tick, View, Waker};

use super::device;
use crate::screen::ScreenApp;
use crate::tape;
use crate::tape::recorder::{Taping, record};
use crate::{clock, root};

const REFRESH: Duration = Duration::from_micros(8_333);
const MOST_OF_FILES: usize = 1 << 20;
const A_FEW_FRAMES: Duration = Duration::from_millis(60);
const LONGEST_WAIT: Duration = Duration::from_secs(30);

type OnFrame = fn(Tick) -> bool;

struct Phone {
    app: Driver<ScreenApp<OnFrame>>,
    woken: Receiver<()>,
    wants_frame: bool,
    due: Option<Instant>,
    last_frame: Instant,
}

impl Phone {
    fn note_next_call(&mut self) {
        let next = self.app.take_next_call();
        self.due = [self.due, next].into_iter().flatten().min();
    }

    fn input(&mut self, input: Input) {
        self.wants_frame |= self.app.input(input);
        self.note_next_call();
    }

    fn frame(&mut self) {
        self.last_frame = Instant::now();
        self.due = self.due.filter(|due| *due > self.last_frame);
        self.wants_frame = self.app.frame();
        self.note_next_call();
    }

    // After the last input there is as much time as the script has, also on a computer that is late with it.
    fn run(&mut self, mut script: VecDeque<(Duration, Input)>, length: Duration) {
        let start = Instant::now();
        let mut end = start + length;
        let last_input = script.back().map_or(length, |(at, _)| *at);
        let time_after_it = length.saturating_sub(last_input);
        loop {
            let now = Instant::now();
            let next_frame = self.last_frame + REFRESH;
            let is_due = self.due.is_some_and(|due| due <= now);
            if now >= end && script.is_empty() {
                return;
            }
            if self.woken.try_recv().is_ok() {
                while self.woken.try_recv().is_ok() {}
                self.input(Input::Woken);
            } else if let Some((_, input)) = script.pop_front_if(|(at, _)| start + *at <= now) {
                self.input(input);
                end = end.max(now + time_after_it);
            } else if (self.wants_frame || is_due) && next_frame <= now {
                self.frame();
            } else {
                let next_input = script.front().map(|(at, _)| start + *at);
                let nexts = [
                    next_input,
                    self.wants_frame.then_some(next_frame),
                    self.due.map(|due| due.max(next_frame)),
                    Some(end),
                ];
                let next = nexts.into_iter().flatten().min().unwrap_or(end);
                let rest = next.saturating_duration_since(now);
                if self.woken.recv_timeout(rest).is_ok() {
                    self.input(Input::Woken);
                }
            }
        }
    }

    fn run_until(&mut self, has_all: impl Fn() -> bool) {
        let start = Instant::now();
        while !has_all() && start.elapsed() < LONGEST_WAIT {
            self.run(VecDeque::new(), A_FEW_FRAMES);
        }
        self.run(VecDeque::new(), A_FEW_FRAMES);
    }
}

#[cfg(test)]
pub(crate) fn tape_reader(
    size: [f32; 2],
    acts: impl IntoIterator<Item = (&'static str, AccessAction)>,
    run: impl FnOnce() -> Result<(), Error>,
) -> Lived {
    live(size, run, |phone| {
        phone.run(VecDeque::new(), A_FEW_FRAMES);
        for (label, action) in acts {
            let elements = phone.app.access();
            let element = elements.iter().find(|element| element.label == label);
            let id = element.expect(label).id;
            phone.wants_frame |= phone.app.perform_access_action(id, action);
            phone.run(VecDeque::new(), A_FEW_FRAMES);
        }
    })
}

/// What is left of an app that was used in real time: its tape, what a screen reader read at the end, and
/// whether it panicked.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Lived {
    pub tape: Vec<u8>,
    pub read: Vec<String>,
    pub panicked: bool,
}

/// Runs an app in real time while a script touches it, and tapes it as a phone does.
#[doc(hidden)]
pub fn tape_live(
    size: [f32; 2],
    script: Vec<(Duration, Input)>,
    length: Duration,
    run: impl FnOnce() -> Result<(), Error>,
) -> Lived {
    live(size, run, |phone| phone.run(script.into(), length))
}

/// Runs and tapes an app as `tape_live` does, until it has all that comes from elsewhere, however long this
/// takes on a slow computer.
#[doc(hidden)]
pub fn tape_live_until(
    size: [f32; 2],
    has_all: impl Fn() -> bool,
    run: impl FnOnce() -> Result<(), Error>,
) -> Lived {
    live(size, run, |phone| phone.run_until(has_all))
}

fn live(
    [width, height]: [f32; 2],
    run: impl FnOnce() -> Result<(), Error>,
    live: impl FnOnce(&mut Phone),
) -> Lived {
    clock::set_override(None);
    device::count_launch();
    let taped = Rc::new(RefCell::new(Vec::new()));
    let kept = Rc::clone(&taped);
    let sink = move |told: &[u8]| {
        let mut kept = kept.borrow_mut();
        if told.starts_with(b"{") {
            kept.clear();
        }
        kept.extend(told);
    };
    record(Taping {
        sink: Box::new(sink),
        has_digests: true,
        most_of_files: MOST_OF_FILES,
        longest: usize::MAX,
    });
    let (config, build) = root::opened_by(run).unwrap_or_else(|error| panic!("{error}"));
    let (sender, woken) = channel();
    let waker = Waker::new(move || {
        let _ = sender.send(());
    });
    let view = View {
        width,
        height,
        scale: 1.0,
        safe_area: Insets::default(),
        bottom_bar: 0.0,
        appearance: Appearance::Light,
        text_scale: 1.0,
        drawn_ahead: [0.0; 2],
    };
    let app = ScreenApp::new(build, config.font, (|_| false) as OnFrame);
    let mut phone = Phone {
        app: Driver::new(app, view, waker),
        woken,
        wants_frame: true,
        due: None,
        last_frame: Instant::now(),
    };
    phone.input(Input::AppState(AppState::Active));
    let lived = catch_unwind(AssertUnwindSafe(|| live(&mut phone)));
    if lived.is_err() {
        tape::note_panic("as a test wants it");
        tape::stop();
        return Lived {
            tape: taped.take(),
            read: Vec::new(),
            panicked: true,
        };
    }
    let elements = phone.app.access().into_iter();
    let read = elements.map(|element| format!("{} {}", element.label, element.value));
    let read = read.collect();
    phone.app.end();
    Lived {
        tape: taped.take(),
        read,
        panicked: false,
    }
}
