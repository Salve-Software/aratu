//! What an app says before it is known: that there is nothing, while the server or the disk is asked.

use std::collections::BTreeSet;

use aratu_ui::{Inspected, Rect};

use crate::conditions::Conditions;
use crate::exploration::{Exploration, Reached, Task};
use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::{Screen, quoted};
use crate::session::{Session, Way};
use crate::shape::{Line, line_of};
use crate::step::Step;

const MOST_TRIES: usize = 3;

pub(crate) struct Texts {
    seen: Vec<(String, Line)>,
    all: Option<BTreeSet<String>>,
}

pub(crate) enum Asked<'a> {
    Server(&'a str),
    Disk,
}

fn has_rows_out_of_sight(element: &Inspected) -> bool {
    let scroll = element.scroll.as_ref().filter(|_| element.kind == "list");
    scroll.is_some_and(|scroll| scroll.ways.iter().any(|way| way.extent > 0.0))
}

impl Texts {
    pub(crate) fn of(screen: &Screen) -> Self {
        let elements = &screen.elements;
        let is_whole = !elements.iter().any(has_rows_out_of_sight);
        let all = || elements.iter().map(|it| it.text.clone()).collect();
        let tells = screen.texts().filter(|(at, it, _)| {
            let is_in_field = (screen.control_around(*at)).is_some_and(|it| it.1.field.is_some());
            !is_in_field && it.text.chars().any(char::is_alphanumeric)
        });
        Self {
            seen: tells
                .map(|(at, it, _)| (it.text.clone(), line_of(screen, at)))
                .collect(),
            all: is_whole.then(all),
        }
    }

    fn lacks(&self, text: &str) -> bool {
        self.all.as_ref().is_some_and(|all| !all.contains(text))
    }

    // Whether it is the same screen, but for what it said of nothing.
    fn is_filled_by(&self, now: &Self) -> bool {
        let is_there = |line: &Line| now.seen.iter().any(|(_, there)| there == line);
        let (still, gone): (Vec<_>, Vec<_>) =
            self.seen.iter().partition(|(_, line)| is_there(line));
        !still.is_empty() && !gone.is_empty() && gone.iter().all(|(text, _)| now.lacks(text))
    }
}

pub(crate) fn place_of(text: &str, screen: &Screen) -> Option<usize> {
    let mut texts = screen.texts();
    texts.find_map(|(at, it, _)| (it.text == text).then_some(at))
}

pub(crate) fn find_early(
    waiting: &Screen,
    nothing: &Texts,
    something: &Texts,
    asked: &Asked<'_>,
) -> Option<(Finding, String)> {
    let mut of_nothing = nothing
        .seen
        .iter()
        .filter(|(text, _)| something.lacks(text));
    let (at, text) = of_nothing.find_map(|(text, _)| Some((place_of(text, waiting)?, text)))?;
    let words = quoted(text);
    let (problem, help) = match asked {
        Asked::Server(address) => (
            format!("this says {words} before {address} has answered, and is wrong once it has"),
            "tell what is on its way from what is not there: show a `loading_state()` until the first \
             answer. `aratu docs server` has code for it",
        ),
        Asked::Disk => (
            format!("this says {words} for a moment, until the rows are read from the disk"),
            "tell what is on its way from what is not there: say this only once the first rows were \
             read. `aratu docs libraries` has code for it",
        ),
    };
    let at = (at, Rect::default());
    let finding = waiting.finding(Rule::ToldTooEarly, at, problem, help);
    Some((finding, text.to_owned()))
}

impl Exploration {
    // The first screen of an app that has nothing yet, and later the same one with what was added.
    pub(crate) fn compare_with_first(&mut self, session: &Session, screen: &Screen) {
        let Way {
            conditions, steps, ..
        } = &session.way;
        if *conditions != Conditions::Good || self.tries_of_disk == MOST_TRIES {
            return;
        }
        match &self.at_first {
            None if steps.is_empty() => self.at_first = Some(Texts::of(screen)),
            Some(nothing) if nothing.is_filled_by(&Texts::of(screen)) => {
                self.tries_of_disk += 1;
                self.tasks.push_back(Task::SlowDisk(session.way.clone()));
            }
            _ => {}
        }
    }

    pub(crate) fn try_slow_disk(&mut self, way: &Way) -> Reached<()> {
        let way = Way {
            conditions: Conditions::SlowDisk,
            ..way.clone()
        };
        let Some(mut session) = self.follow(&way)? else {
            return Ok(());
        };
        self.take(&mut session, &Step::OpenAgain)?;
        let waiting = self.read(&mut session)?;
        let there = session.way.clone();
        self.take(&mut session, &Step::Settle)?;
        let something = Texts::of(&self.read(&mut session)?);
        let nothing = self.at_first.as_ref();
        let early =
            nothing.and_then(|nothing| find_early(&waiting, nothing, &something, &Asked::Disk));
        if let Some((finding, text)) = early {
            self.tries_of_disk = MOST_TRIES;
            self.note(Found::new(finding, Phone::Usual, there, Proof::Early(text)));
        }
        Ok(())
    }
}
