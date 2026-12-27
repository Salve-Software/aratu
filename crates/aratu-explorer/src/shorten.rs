//! The fewest steps that lead to a finding, and the test that has them.

use std::fs;
use std::path::Path;

use aratu_ui::{Rect, Warning, images, take_warnings};

use crate::conditions::Conditions;
use crate::drawings::is_drawn_in;
use crate::early::place_of;
use crate::exploration::{Crashed, Exploration, Reached, of_crash};
use crate::finding::{Finding, Rule};
use crate::kept::find_lost;
use crate::loading::still_loads;
use crate::old::{find_old_words, finding_of};
use crate::report::{Found, MOST_IN_FULL, Proof, framed, key_of, name_of_test, write_test};
use crate::rules;
use crate::screen::Screen;
use crate::scrolling::is_stuck;
use crate::servers::Snapshot;
use crate::session::{Failure, Session, Way};
use crate::step::Step;
use crate::watchdog::caught;

const MOST_TRIES: usize = 60;
const MOST_AT_ONCE: usize = 2;
pub(crate) const PICTURES: &str = "target/explorer";
const SCALE: f32 = 2.0;

// How far it got, for the next thread to go on after a panic of the app.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shortened {
    done: usize,
    tries: usize,
    is_good_tried: bool,
    fewer_at_once: usize,
    from_end: usize,
}

struct Tried {
    again: Option<(Finding, Proof)>,
    has_crashed: bool,
}

impl Proof {
    fn last_steps(&self) -> usize {
        match self {
            Self::Panic | Self::Told | Self::Look | Self::Blank(_) | Self::Nothing => 0,
            Self::Stuck | Self::Lost(_) | Self::Old(_) | Self::Loads => 1,
            Self::Silent | Self::Early(_) => 2,
        }
    }

    fn find_again(
        &self,
        found: &Found,
        session: &mut Session,
        before: &Screen,
    ) -> Option<(Finding, Self)> {
        let screen = Screen::of(&session.app);
        let is_same = |finding: &Finding| key_of(finding) == found.key();
        let finding = match self {
            Self::Panic => None,
            Self::Nothing => Some(found.finding.clone()),
            Self::Told => {
                let mut warnings = take_warnings().into_iter();
                warnings.find_map(|Warning { mistake, place }| {
                    let finding = finding_of(mistake, place?);
                    is_same(&finding).then_some(finding)
                })
            }
            Self::Old(read_at) => {
                let mut warnings = take_warnings().into_iter();
                let is_told = warnings.any(|warning| warning.place == Some(*read_at));
                find_old_words(None, before, &screen, read_at).filter(|_| is_told)
            }
            Self::Loads => still_loads(&screen).filter(is_same),
            Self::Look if session.app.is_moving() => None,
            Self::Look => {
                let picture = session.app.picture();
                let mut findings = rules::judge(&screen, Some(&picture)).into_iter();
                findings.find(is_same)
            }
            Self::Stuck => is_stuck(&screen).filter(|_| before.read == screen.read),
            Self::Blank(label) => {
                let is_blank = is_drawn_in(&screen, label) == Some(false);
                is_blank.then(|| found.finding.clone())
            }
            Self::Early(text) => {
                place_of(text, &screen)?;
                session.take(&Step::Settle).ok()?;
                let is_gone = place_of(text, &Screen::of(&session.app)).is_none();
                is_gone.then(|| found.finding.clone())
            }
            Self::Lost(_) => {
                let (finding, words) = find_lost(before, &screen)?;
                return is_same(&finding).then_some((finding, Self::Lost(words)));
            }
            Self::Silent => {
                let waiting = Snapshot::of(&screen);
                session.take(&Step::Settle).ok()?;
                let is_silent = Snapshot::of(&Screen::of(&session.app)) == waiting;
                is_silent.then(|| found.finding.clone())
            }
        };
        finding.map(|finding| (finding, self.clone()))
    }
}

impl Exploration {
    fn is_late(&self) -> bool {
        self.began.elapsed() >= self.limit.time
    }

    pub(crate) fn shorten_all(&mut self) -> Reached<()> {
        if self.shortened.done == 0 && self.shortened.tries == 0 {
            self.found.sort_by_key(|found| found.finding.rule);
        }
        while let Some(mut found) = self.found.get(self.shortened.done).cloned() {
            if let Some(shorter) = self.next_shorter(&found) {
                let Tried { again, has_crashed } = self.try_way(&found, &shorter);
                if let Some((finding, proof)) = again {
                    if shorter.steps.len() < found.way.steps.len() {
                        self.shortened.from_end = self.shortened.from_end.saturating_sub(1);
                    }
                    let known = &mut self.found[self.shortened.done];
                    (known.way, known.finding, known.proof) = (shorter, finding, proof);
                }
                if has_crashed {
                    return Err(Crashed);
                }
                continue;
            }
            let Tried { again, has_crashed } = self.write(&mut found);
            if again.is_some() {
                self.found[self.shortened.done] = found;
                self.shortened.done += 1;
            } else {
                self.found.remove(self.shortened.done);
            }
            self.shortened = Shortened {
                done: self.shortened.done,
                ..Shortened::default()
            };
            if has_crashed {
                return Err(Crashed);
            }
        }
        Ok(())
    }

    fn next_shorter(&mut self, found: &Found) -> Option<Way> {
        let is_fixed = found.proof == Proof::Nothing || self.shortened.done >= MOST_IN_FULL;
        let is_good = matches!(
            found.way.conditions,
            Conditions::Good | Conditions::LateFailure
        );
        if !is_fixed && !is_good && !self.shortened.is_good_tried {
            self.shortened.is_good_tried = true;
            return Some(Way {
                conditions: Conditions::Good,
                ..found.way.clone()
            });
        }
        while !is_fixed && !self.is_late() && self.shortened.tries < MOST_TRIES {
            let at_once = self.shortened.fewer_at_once + 1;
            if at_once > MOST_AT_ONCE {
                return None;
            }
            let kept = found.proof.last_steps() + self.shortened.from_end + at_once;
            let Some(at) = found.way.steps.len().checked_sub(kept) else {
                self.shortened.fewer_at_once += 1;
                self.shortened.from_end = 0;
                continue;
            };
            self.shortened.tries += 1;
            self.shortened.from_end += 1;
            let mut way = found.way.clone();
            way.steps.drain(at..at + at_once);
            return Some(way);
        }
        None
    }

    fn try_way(&mut self, found: &Found, way: &Way) -> Tried {
        self.steps += 1 + way.steps.len();
        take_warnings();
        let last = found.proof.last_steps().min(1).min(way.steps.len());
        let mut first = way.clone();
        let rest = first.steps.split_off(way.steps.len() - last);
        let follow = || {
            let mut session = Session::follow(&self.run, &first, &self.watch)?;
            let failed = |failure| (failure, way.clone());
            let before = session.read().map_err(failed)?;
            for step in &rest {
                session.take(step).map_err(failed)?;
            }
            Ok((session, before))
        };
        tried(found, &mut follow())
    }

    // On a display with all of its pixels, as each test has it. What is not wrong there is left out.
    fn write(&mut self, found: &mut Found) -> Tried {
        let mut code = Vec::new();
        take_warnings();
        let mut done = self.follow_and_write(found, &mut code);
        let tried = tried(found, &mut done);
        if let Some((finding, proof)) = tried.again.clone() {
            found.test = write_test(&self.name_among_others(finding.rule), &code, &proof);
            (found.finding, found.proof) = (finding, proof);
            let session = done.as_mut().ok().map(|(session, _)| session);
            found.picture = session.and_then(|session| self.picture_of(found, session));
        }
        tried
    }

    fn name_among_others(&self, rule: Rule) -> String {
        let done = &self.found[..self.shortened.done];
        let name = name_of_test(rule);
        match done.iter().filter(|it| it.finding.rule == rule).count() {
            0 => name.to_owned(),
            before => format!("{name}_{}", before + 1),
        }
    }

    fn follow_and_write(
        &self,
        found: &Found,
        code: &mut Vec<String>,
    ) -> Result<(Session, Screen), (Failure, Way)> {
        let Way {
            conditions, steps, ..
        } = &found.way;
        let failed = |failure| (failure, found.way.clone());
        code.extend(conditions.code_to_begin());
        code.push(format!("let mut app = Headless::launch({});", self.name));
        code.extend(conditions.code_to_go_on());
        let launched = Session::launch(&self.run, conditions.clone(), &self.watch, true);
        let mut session = launched.map_err(failed)?;
        if found.way.has_rested {
            code.push(conditions.code_of_rest());
            session.rest().map_err(failed)?;
        }
        let proof = steps.len().saturating_sub(found.proof.last_steps().min(1));
        let mut before = None;
        for (at, step) in steps.iter().enumerate() {
            if at == proof {
                before = Some(session.read().map_err(failed)?);
                let kept = match found.proof {
                    Proof::Stuck => Some("let before = app.elements();"),
                    Proof::Old(_) => Some("let before = app.read();"),
                    _ => None,
                };
                code.extend(kept.map(str::to_owned));
            }
            session
                .take_and_write(step, &self.name, code)
                .map_err(failed)?;
        }
        let before = match before {
            Some(before) => before,
            None => session.read().map_err(failed)?,
        };
        Ok((session, before))
    }

    fn picture_of(&self, found: &Found, session: &mut Session) -> Option<String> {
        if found.finding.frame == Rect::default() {
            return None;
        }
        session.app.set_display_scale(SCALE);
        let picture = caught(|| session.app.picture()).ok()?;
        let framed = framed(&picture, found.finding.frame, SCALE);
        let file = images::encode(&framed, images::Format::Png).ok()?;
        let number = self.shortened.done + 1;
        let path = format!("{PICTURES}/{}-{number}.png", self.test_name);
        fs::create_dir_all(PICTURES).ok()?;
        fs::write(Path::new(&path), file).ok()?;
        Some(path)
    }
}

fn tried(found: &Found, done: &mut Result<(Session, Screen), (Failure, Way)>) -> Tried {
    let (again, has_crashed) = match done {
        Err((Failure::NotThere, _)) => (None, false),
        Err((Failure::Crash(crash), _)) => {
            let finding = of_crash(crash);
            let is_same = found.proof == Proof::Panic && key_of(&finding) == found.key();
            (is_same.then_some((finding, Proof::Panic)), true)
        }
        Ok((session, before)) => {
            let again = caught(|| found.proof.find_again(found, session, before));
            let has_crashed = again.is_err();
            (again.ok().flatten(), has_crashed)
        }
    };
    Tried { again, has_crashed }
}
