//! What happened to an app, in its order: the calls of the shell, what came from other threads and from
//! outside, and what the system answered. An app that gets the same again does the same again.

pub(crate) mod arrivals;
pub(crate) mod at_work;
mod bytes;
pub(crate) mod calls;
mod facts;
pub(crate) mod findings;
pub(crate) mod gate;
pub(crate) mod moments;
pub(crate) mod private;
pub(crate) mod recorder;
pub(crate) mod server;
mod session_file;

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;

use arrivals::Arrival;
pub use facts::{fact, fact_of_now, from_outside, note_files, note_folder};
use findings::Answer;
use gate::{Pass, Take, Ticket, What};
use moments::Told;
pub use private::{address_without_values, text_without_secrets, without_secrets};
use recorder::Recorder;
pub use recorder::{note_panic, record_session_with, show_tool};
pub use session_file::{end_session, record_session};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::clock;
use crate::host::pictures::taped;
use crate::of_tests::OfTests;

struct Player {
    facts: FxHashMap<String, Vec<u8>>,
    answers: Arc<FxHashMap<String, Vec<Answer>>>,
    clock: (i64, Instant),
}

enum Tape {
    Recording(Box<Recorder>),
    Playing(Player),
}

struct Running {
    tape: Tape,
    asked: FxHashMap<&'static str, u64>,
}

static IS_EVER_ON: OfTests = OfTests::new();

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

// In an app that has none, the compiler sees that this is never so.
pub(crate) fn is_ever_on() -> bool {
    IS_EVER_ON.is_on()
}

// Nothing is told of a panic in the middle of this.
fn with<R>(f: impl FnOnce(&mut Running) -> R) -> Option<R> {
    if !is_ever_on() {
        return None;
    }
    let told = RUNNING.with(|running| Some(running.try_borrow_mut().ok()?.as_mut().map(f)));
    told.flatten()
}

fn recording<R>(f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    let answer = with(|running| match &mut running.tape {
        Tape::Recording(recorder) => Some(f(recorder)),
        Tape::Playing(_) => None,
    });
    answer.flatten()
}

fn playing<R>(f: impl FnOnce(&mut Player) -> R) -> Option<R> {
    let answer = with(|running| match &mut running.tape {
        Tape::Playing(player) => Some(f(player)),
        Tape::Recording(_) => None,
    });
    answer.flatten()
}

pub(crate) fn is_on() -> bool {
    with(|_| ()).is_some()
}

pub(crate) fn is_playing() -> bool {
    playing(|_| ()).is_some()
}

pub(crate) fn is_recording() -> bool {
    recording(|_| ()).is_some()
}

/// Returns whether the app is recorded, or played again from a session. Do then one by one what is otherwise done
/// together because it came at the same time, or it is not the same the next time.
pub fn is_taped() -> bool {
    is_on() || at_work::is_asking()
}

/// Returns whether an app is played again from its tape on this thread, or on the one that it works for.
#[doc(hidden)]
pub fn is_played() -> bool {
    is_playing() || at_work::is_played()
}

fn begin(tape: Tape) {
    IS_EVER_ON.turn_on();
    gate::build(matches!(tape, Tape::Playing(_)));
    RUNNING.set(Some(Running {
        tape,
        asked: FxHashMap::default(),
    }));
}

pub(crate) fn play() {
    begin(Tape::Playing(Player {
        facts: FxHashMap::default(),
        answers: Arc::default(),
        clock: (0, clock::now()),
    }));
}

pub(crate) fn stop() {
    if !is_ever_on() {
        return;
    }
    clock::hold(None);
    server::forget_all();
    gate::tear_down();
    drop(RUNNING.take());
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&RUNNING, None);
    gate::keep_per_app(kept);
    server::keep_per_app(kept);
}

fn open_and_note(name: &str, take: Option<Take>) -> (Ticket, Pass) {
    let (ticket, pass) = gate::open(name, take);
    recording(|recorder| recorder.teller.door(ticket.door(), name));
    (ticket, pass)
}

fn open(name: &str, take: impl FnMut(What) -> bool + 'static) -> (Ticket, Pass) {
    open_and_note(name, Some(Box::new(take)))
}

pub(crate) fn door_for_own(name: impl FnOnce() -> &'static str) -> Option<(Ticket, Pass)> {
    is_on().then(|| open_and_note(name(), None))
}

pub(crate) fn door_to_outside(
    name: &str,
    mut take: impl FnMut(&[u8]) -> bool + 'static,
) -> (Ticket, Pass) {
    open(name, move |what| match what {
        What::Told(told) => take(&told),
        What::Served(_) => false,
    })
}

pub(crate) fn unix_millis() -> Option<i64> {
    let since = |began: Instant| clock::now().saturating_duration_since(began).as_millis() as i64;
    with(|running| match &running.tape {
        Tape::Recording(recorder) => recorder.unix_at_begin + since(recorder.began),
        Tape::Playing(player) => player.clock.0 + since(player.clock.1),
    })
}

pub(crate) fn learn(told: &Told, folder: &Path) {
    for (name, content) in &told.files {
        let file = folder.join(name);
        let made = file.parent().map_or(Ok(()), fs::create_dir_all);
        if let Err(error) = made.and_then(|()| fs::write(&file, content)) {
            eprintln!("cannot write {}: {error}", file.display());
        }
    }
    gate::learn_doors(&told.doors);
    playing(|player| {
        player.facts.extend(told.facts.iter().cloned());
        if !told.answers.is_empty() {
            player.answers = at_work::sorted(&told.answers);
        }
        if let Some(millis) = told.unix_millis {
            player.clock = (millis, clock::now());
        }
    });
}

pub(crate) fn let_in(arrival: Arrival, longest: Duration) -> bool {
    match arrival {
        Arrival::Image(number) => taped::let_in(number, longest),
        other => gate::let_in(other, longest),
    }
}

pub(crate) fn let_in_what_is_made() {
    gate::let_all_in(|_| {});
    taped::let_all_in();
}
