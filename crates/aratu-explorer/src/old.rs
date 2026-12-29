//! Words that did not follow a change: Aratu tells that a signal was read only once, and the app says
//! something else there once it is opened again.

use std::panic::Location;

use aratu_ui::{Mistake, Rect, Warning, take_warnings};

use crate::exploration::{Exploration, Reached, Task};
use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::{Screen, is_of_app, quoted};
use crate::session::{Session, Way};
use crate::shape::{Line, line_of};
use crate::step::Step;

const MOST_TRIES: usize = 3;

pub(crate) type Spot = &'static Location<'static>;

pub(crate) fn finding_of(mistake: Mistake, place: Spot) -> Finding {
    Finding {
        rule: Rule::Warning,
        problem: mistake.problem().into(),
        help: mistake.help().into(),
        frame: Rect::default(),
        place: Some(place.into()),
    }
}

fn words_of(screen: &Screen) -> Vec<(Line, &str, Rect)> {
    let texts = screen.texts().filter(|(at, ..)| {
        let control = screen.control_around(*at);
        control.is_none_or(|(_, access)| access.field.is_none())
    });
    let words = texts.map(|(at, text, seen)| (line_of(screen, at), text.text.as_str(), seen));
    words.filter(|(_, words, _)| !words.is_empty()).collect()
}

fn lines_of(words: &[(Line, &str, Rect)]) -> Vec<Line> {
    words.iter().map(|it| it.0).collect()
}

// Of the same screen, and of a text that is made in the file that reads the signal.
pub(crate) fn find_old_words(
    first: Option<&Screen>,
    shown: &Screen,
    opened_again: &Screen,
    read_at: Spot,
) -> Option<Finding> {
    let [before, after] = [shown, opened_again].map(words_of);
    if lines_of(&before) != lines_of(&after) {
        return None;
    }
    let first = first.map(words_of);
    let was_there = |(line, words, _): &(Line, &str, Rect)| {
        let is_same = |before: &(Line, &str, Rect)| (before.0, before.1) == (*line, *words);
        first.as_ref().is_none_or(|first| first.iter().any(is_same))
    };
    let mut pairs = before.iter().zip(&after);
    let (old, new) = pairs.find(|(old, new)| {
        let (file, line, _) = old.0;
        let is_beside = file == read_at.file() && line >= read_at.line();
        is_beside && old.1 != new.1 && was_there(old)
    })?;
    let (frame, [old, new]) = (old.2, [old.1, new.1].map(quoted));
    Some(Finding {
        rule: Rule::Warning,
        problem: format!(
            "{old} is old, and is {new} once the app is opened again: a signal is read here only once"
        ),
        help: Mistake::ReadOnce.help().into(),
        frame,
        place: Some(read_at.into()),
    })
}

impl Exploration {
    pub(crate) fn hear_warnings(&mut self, session: &Session) {
        for Warning { mistake, place } in take_warnings() {
            let Some(place) = place.filter(|place| is_of_app(place.file())) else {
                continue;
            };
            let way = session.way.clone();
            if mistake != Mistake::ReadOnce {
                let finding = finding_of(mistake, place);
                self.note(Found::new(finding, Phone::Usual, way, Proof::Told));
                continue;
            }
            let tries = self.tries_of_old.entry(place).or_default();
            if *tries < MOST_TRIES && !way.steps.is_empty() {
                *tries += 1;
                self.tasks.push_back(Task::OldWords(way, place));
            }
        }
    }

    pub(crate) fn look_for_old_words(&mut self, way: &Way, read_at: Spot) -> Reached<()> {
        let mut before = way.clone();
        let Some(last) = before.steps.pop() else {
            return Ok(());
        };
        let Some(mut session) = self.follow(&before)? else {
            return Ok(());
        };
        let first = self.read(&mut session)?;
        if !self.take(&mut session, &last)? {
            return Ok(());
        }
        let shown = self.read(&mut session)?;
        self.take(&mut session, &Step::Restart)?;
        let opened_again = self.read(&mut session)?;
        if let Some(finding) = find_old_words(Some(&first), &shown, &opened_again, read_at) {
            let way = session.way.clone();
            self.note(Found::new(finding, Phone::Usual, way, Proof::Old(read_at)));
        }
        Ok(())
    }
}
