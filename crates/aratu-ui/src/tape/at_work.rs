//! What a thread that works for an app knows of its tape.

use std::cell::RefCell;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::findings::{Answer, Findings};
use super::gate::Ticket;
use super::{Tape, with};
use crate::of_tests::OfTests;

type Answers = FxHashMap<String, Vec<Answer>>;

#[derive(Clone)]
enum TapeOfApp {
    Recorded(Arc<Findings>),
    Played(Arc<Answers>),
}

impl TapeOfApp {
    fn is_of_the_same_app(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Recorded(own), Self::Recorded(other)) => Arc::ptr_eq(own, other),
            (Self::Played(own), Self::Played(other)) => Arc::ptr_eq(own, other),
            _ => false,
        }
    }
}

pub(crate) struct AtWork {
    work: Option<u64>,
    tape: TapeOfApp,
    asked: FxHashMap<&'static str, u64>,
}

static IS_EVER_TAPED: OfTests = OfTests::new();

thread_local! {
    static AT_WORK: RefCell<Option<AtWork>> = const { RefCell::new(None) };
}

fn with_work<R>(f: impl FnOnce(&mut AtWork) -> Option<R>) -> Option<R> {
    if !IS_EVER_TAPED.is_on() {
        return None;
    }
    AT_WORK.with_borrow_mut(|work| work.as_mut().and_then(f))
}

pub(crate) fn for_work(ticket: Option<&Ticket>) -> Option<AtWork> {
    let tape = with(|running| match &running.tape {
        Tape::Recording(recorder) => TapeOfApp::Recorded(Arc::clone(&recorder.findings)),
        Tape::Playing(player) => TapeOfApp::Played(Arc::clone(&player.answers)),
    })?;
    IS_EVER_TAPED.turn_on();
    Some(AtWork {
        work: ticket.map(Ticket::door),
        tape,
        asked: FxHashMap::default(),
    })
}

// Returns whether the thread worked for another app before.
pub(crate) fn set(work: Option<AtWork>) -> bool {
    if !IS_EVER_TAPED.is_on() {
        return false;
    }
    let is_same = AT_WORK.with_borrow(|before| match (before, &work) {
        (Some(before), Some(work)) => before.tape.is_of_the_same_app(&work.tape),
        (None, None) => true,
        _ => false,
    });
    drop(AT_WORK.replace(work));
    !is_same
}

pub(super) fn is_asking() -> bool {
    with_work(|at_work| at_work.work).is_some()
}

pub(super) fn is_played() -> bool {
    let is_played = with_work(|at_work| Some(matches!(at_work.tape, TapeOfApp::Played(_))));
    is_played == Some(true)
}

pub(super) fn findings() -> Option<Arc<Findings>> {
    with_work(|at_work| match &at_work.tape {
        TapeOfApp::Recorded(findings) => Some(Arc::clone(findings)),
        TapeOfApp::Played(_) => None,
    })
}

pub(super) fn sorted(told: &[Answer]) -> Arc<Answers> {
    let mut answers = Answers::default();
    for answer in told {
        let same = answers.entry(answer.question.clone()).or_default();
        same.push(answer.clone());
    }
    Arc::new(answers)
}

// The answer to a question may change. What some work got is what the last one before it was told.
fn answer_to(work: u64, answers: &[Answer]) -> Option<&Answer> {
    let known = answers.iter().filter(|answer| answer.work <= work);
    known.max_by_key(|answer| answer.work).or(answers.first())
}

pub(super) fn fact<T: Serialize + DeserializeOwned>(
    question: impl FnOnce() -> String,
    ask: impl FnOnce() -> T,
) -> T {
    let known = with_work(|at_work| Some((at_work.work?, at_work.tape.clone())));
    let Some((work, tape)) = known else {
        return ask();
    };
    let question = question();
    match tape {
        TapeOfApp::Recorded(findings) => {
            let answer = ask();
            if let Ok(json) = serde_json::to_vec(&answer) {
                findings.note_answer(Answer {
                    work,
                    question,
                    json,
                });
            }
            answer
        }
        TapeOfApp::Played(answers) => {
            let answer = answers.get(&question);
            let answer = answer.and_then(|answers| answer_to(work, answers));
            let answer = answer.and_then(|answer| serde_json::from_slice(&answer.json).ok());
            answer.unwrap_or_else(ask)
        }
    }
}

pub(super) fn numbered(kind: &'static str) -> String {
    let count = with_work(|at_work| {
        let count = at_work.asked.entry(kind).or_default();
        *count += 1;
        Some((*count, at_work.work?))
    });
    let (count, work) = count.unwrap_or_default();
    format!("{kind} {count} of work {work}")
}
