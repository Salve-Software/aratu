//! Makes a tape: each call of the shell with what arrived before it, and what the app found out in it.

use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use aratu_scene::Scene;
use aratu_shell::stage::Times;
use aratu_shell::{AccessAction, Cx, Preferences, View};

use super::arrivals::Arrival;
use super::calls::{At, Call};
use super::findings::Findings;
use super::moments::{Arrivals, Teller, first_line};
use super::{Tape, begin, gate, is_recording, recording, with};
use crate::clock;
use crate::host::inspector::touches;
use crate::host::pictures::taped;

const DRIFT: i64 = 500;
const MOST_OF_FILES: usize = 16 << 20;
const LONGEST: usize = 64 << 20;

type Sink = Box<dyn FnMut(&[u8])>;

pub(crate) struct Taping {
    pub(crate) sink: Sink,
    pub(crate) has_digests: bool,
    pub(crate) most_of_files: usize,
    pub(crate) longest: usize,
}

pub(super) struct Recorder {
    pub(super) teller: Teller,
    pub(super) taping: Taping,
    pub(super) findings: Arc<Findings>,
    pub(super) began: Instant,
    pub(super) unix_at_begin: i64,
    preferences: Option<Preferences>,
    shows_tool: bool,
    length: usize,
    is_over: bool,
}

fn millis_of_system() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as i64
}

/// Records what is done in the app of this thread from now on, for a `Replay`. `sink` gets the file of the
/// session bit by bit, and one that begins with `{` when a new version of the code begins another.
#[doc(hidden)]
pub fn record_session_with(sink: impl FnMut(&[u8]) + 'static) {
    record(Taping {
        sink: Box::new(sink),
        has_digests: true,
        most_of_files: MOST_OF_FILES,
        longest: LONGEST,
    });
}

pub(crate) fn record(taping: Taping) {
    clock::hold(Some(Instant::now()));
    let mut recorder = Recorder {
        teller: Teller::default(),
        taping,
        findings: Arc::default(),
        began: clock::now(),
        unix_at_begin: 0,
        preferences: None,
        shows_tool: false,
        length: 0,
        is_over: false,
    };
    recorder.begin();
    begin(Tape::Recording(Box::new(recorder)));
}

impl Recorder {
    fn begin(&mut self) {
        self.began = clock::now();
        self.unix_at_begin = millis_of_system();
        self.findings.begin(self.taping.most_of_files);
        self.length = 0;
        (self.taping.sink)(&first_line(self.unix_at_begin));
        self.teller.clock(self.unix_at_begin);
    }

    fn at(&self, time: Instant) -> At {
        time.saturating_duration_since(self.began).as_nanos() as At
    }

    // The clock of the user may be set, or go on while the phone sleeps.
    fn look_at_the_clock(&mut self, now: Instant) {
        let gone = now.saturating_duration_since(self.began).as_millis() as i64;
        let is = millis_of_system();
        if (is - gone - self.unix_at_begin).abs() > DRIFT {
            self.unix_at_begin = is - gone;
            self.teller.clock(is);
        }
    }

    fn tell_findings(&mut self) {
        for finding in self.findings.take() {
            self.teller.finding(finding);
        }
    }

    fn give(&mut self) {
        self.tell_findings();
        let told = std::mem::take(&mut self.teller.out.bytes);
        if told.is_empty() || self.is_over {
            return;
        }
        self.length += told.len();
        self.is_over = self.length > self.taping.longest;
        if !self.is_over {
            (self.taping.sink)(&told);
        }
    }
}

fn let_all_in() -> Arrivals {
    let mut arrivals = Arrivals::default();
    gate::let_all_in(|arrival| arrivals.add(arrival));
    for image in taped::let_all_in() {
        arrivals.add(&Arrival::Image(image));
    }
    arrivals
}

// It is given before it is made, as the app may end in it.
fn note(call: &Call, times: Option<(View, Times)>, arrivals: Arrivals) {
    let now = clock::now();
    recording(|recorder| {
        recorder.tell_findings();
        let (view, Times { input, seen }) = match times {
            Some((view, times)) => (Some(view), times),
            None => (None, Times::default()),
        };
        let [input, seen] = [input, seen].map(|time| time.map(|time| recorder.at(time)));
        let at = recorder.at(now);
        (recorder.teller).call(at, (view, input, seen), arrivals, call);
        recorder.look_at_the_clock(now);
        recorder.give();
    });
}

pub(crate) fn begin_call(cx: &Cx, call: impl FnOnce(&dyn Fn(Instant) -> At) -> Call) {
    let Some(began) = recording(|recorder| recorder.began) else {
        return;
    };
    clock::hold(Some(Instant::now()));
    let at = |time: Instant| time.saturating_duration_since(began).as_nanos() as At;
    let arrivals = let_all_in();
    note(&call(&at), Some((cx.view, cx.times())), arrivals);
}

#[must_use]
pub(crate) struct ClockStandsStill;

impl Drop for ClockStandsStill {
    fn drop(&mut self) {
        clock::hold(None);
    }
}

pub(crate) fn note_call(call: impl FnOnce() -> Call) -> Option<ClockStandsStill> {
    if !is_recording() {
        return None;
    }
    clock::hold(Some(Instant::now()));
    let call = call();
    if let Call::Prefer(now) = call {
        recording(|recorder| recorder.preferences = Some(now));
    }
    note(&call, None, Arrivals::default());
    Some(ClockStandsStill)
}

pub(crate) fn begin_again(cx: &Cx, save: impl FnOnce() -> Vec<u8>) {
    if !is_recording() {
        return;
    }
    let saved = save();
    with(|running| running.asked.clear());
    let known = recording(|recorder| {
        let before = std::mem::take(&mut recorder.teller);
        recorder.begin();
        recorder.teller.go_on_with(before);
        (Arc::clone(&recorder.findings), recorder.preferences)
    });
    let (findings, preferences) = known.unwrap_or_default();
    findings.look_again();
    if let Some(preferences) = preferences {
        note(&Call::Prefer(preferences), None, Arrivals::default());
    }
    note(&Call::Restore(saved), None, Arrivals::default());
    let times = Some((cx.view, cx.times()));
    note(&Call::Start, times, Arrivals::default());
}

pub(crate) fn end_call(scene: &Scene) {
    let is_wanted = recording(|recorder| {
        recorder.taping.has_digests && !recorder.shows_tool && !recorder.is_over
    });
    let digest = (is_wanted == Some(true)).then(|| digest_of(scene));
    recording(|recorder| {
        recorder.teller.digest(digest);
        recorder.give();
        clock::hold(None);
    });
}

pub(crate) fn digest_of(scene: &Scene) -> u32 {
    let digest = scene.digest(clock::now());
    (digest ^ digest >> 32) as u32
}

/// Tells that a tool for who makes the app is over it, or no longer: the app that is played has none.
#[doc(hidden)]
pub fn show_tool(is_shown: bool) {
    recording(|recorder| recorder.shows_tool = is_shown);
}

pub(crate) fn note_touch(scene: &Scene, at: [f32; 2]) {
    if !is_recording() {
        return;
    }
    if touches::is_tool_touched(scene, at) {
        recording(|recorder| recorder.teller.tool_touched());
    } else if let Some(touched) = touches::touched(scene, at) {
        recording(|recorder| recorder.teller.touched(&touched));
    }
}

pub(crate) fn note_action(id: u64, action: &AccessAction) {
    let is_a_look = matches!(
        action,
        AccessAction::Reveal | AccessAction::SetFocusRing { .. }
    );
    if is_a_look || !is_recording() {
        return;
    }
    if let Some(acted_on) = touches::with_id(id) {
        recording(|recorder| recorder.teller.touched(&acted_on));
    }
}

pub(super) fn end_tape() {
    recording(|recorder| recorder.is_over = true);
}

/// Tells what the app ended with, on whose tape nothing follows.
#[doc(hidden)]
pub fn note_panic(told: &str) {
    recording(|recorder| {
        recorder.teller.panic(told);
        recorder.give();
    });
}
