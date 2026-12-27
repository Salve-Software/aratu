//! Chooses what to try next, does it, and looks at the screen that it leads to.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use aratu_ui::{Image, Rect, net, take_warnings};

use crate::choices::{Kind, choices_on};
use crate::conditions::Conditions;
use crate::drawings::Drawings;
use crate::early::Texts;
use crate::finding::{Finding, Place, Rule};
use crate::loading::still_loads;
use crate::map::{Arrival, Goal, Map, Novelty};
use crate::old::Spot;
use crate::phone::Phone;
use crate::random::Random;
use crate::report::{Found, Proof, Report};
use crate::rules;
use crate::screen::Screen;
use crate::session::{Failure, Run, Session, Way};
use crate::shape::{Shape, shape_of};
use crate::sheet::Sheet;
use crate::shorten::Shortened;
use crate::step::Step;
use crate::steps::Steps;
use crate::watchdog::{Crash, Watchdog, caught};

const LONGEST_WAY: usize = 24;
const LEAST_REPEATED: usize = 200;
const LONGEST_WALK: usize = 10;
const CHANCE_OF_A_WALK: f32 = 0.1;
const CHANCE_OF_OTHER_CONDITIONS: f32 = 0.4;
const PART_FOR_EXPLORING: f32 = 0.75;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limit {
    pub(crate) steps: Steps,
    pub(crate) time: Duration,
    pub(crate) seed: u64,
}

pub(crate) enum Task {
    Open(Conditions),
    Phones(Way),
    Server(Way, net::Request),
    OldWords(Way, Spot),
    Loading(Way),
    SlowDisk(Way),
}

// The app panicked, and what this thread holds of the framework is not whole anymore.
pub(crate) struct Crashed;

pub(crate) type Reached<T> = Result<T, Crashed>;

type There = (Session, Arrival);

pub(crate) struct Exploration {
    pub(crate) run: Run,
    pub(crate) watch: Arc<Watchdog>,
    pub(crate) limit: Limit,
    pub(crate) caller: Place,
    pub(crate) name: String,
    pub(crate) test_name: String,
    pub(crate) found: Vec<Found>,
    pub(crate) shortened: Shortened,
    pub(crate) steps: usize,
    pub(crate) tasks: VecDeque<Task>,
    pub(crate) asked: BTreeSet<String>,
    pub(crate) tries_of_old: BTreeMap<Spot, usize>,
    pub(crate) at_first: Option<Texts>,
    pub(crate) tries_of_disk: usize,
    pub(crate) began: Instant,
    pub(crate) map: Map,
    pub(crate) sheet: Sheet,
    drawings: Drawings,
    random: Random,
    parts_on_phones: Shape,
    launches: usize,
    walk_left: usize,
    ends_at: Option<usize>,
    new_at: usize,
}

impl Exploration {
    pub(crate) fn new(
        run: Run,
        limit: Limit,
        (caller, name): (Place, String),
        watch: Arc<Watchdog>,
    ) -> Self {
        let first = [Conditions::Good, Conditions::SlowDisk].map(Task::Open);
        let thread = thread::current();
        let test = thread.name().and_then(|name| name.rsplit("::").next());
        Self {
            run,
            watch,
            limit,
            caller,
            name,
            test_name: test.unwrap_or("app").to_owned(),
            found: Vec::new(),
            shortened: Shortened::default(),
            steps: 0,
            tasks: VecDeque::from(first),
            asked: BTreeSet::new(),
            tries_of_old: BTreeMap::new(),
            at_first: None,
            tries_of_disk: 0,
            began: Instant::now(),
            random: Random::new(limit.seed),
            map: Map::default(),
            sheet: Sheet::default(),
            drawings: Drawings::default(),
            parts_on_phones: Shape::new(),
            launches: 0,
            walk_left: 0,
            ends_at: None,
            new_at: 0,
        }
    }

    pub(crate) fn report(&self) -> Report {
        Report {
            findings: self.found.clone(),
            screens: self.map.len(),
            steps: self.steps,
            launches: self.launches,
            time: self.began.elapsed(),
            sheet: None,
        }
    }

    pub(crate) fn last_report(&self) -> Report {
        Report {
            sheet: self.sheet.write(&self.test_name),
            ..self.report()
        }
    }

    fn is_spent(&self) -> bool {
        let time = self.limit.time.mul_f32(PART_FOR_EXPLORING);
        let are_enough = self.limit.steps.are_enough(self.steps, self.new_at);
        are_enough || self.began.elapsed() >= time
    }

    pub(crate) fn go_on(&mut self) -> bool {
        take_warnings();
        self.try_all().is_ok() && self.shorten_all().is_ok()
    }

    fn try_all(&mut self) -> Reached<()> {
        let mut here: Option<There> = None;
        while !self.is_spent() {
            if let Some(task) = self.tasks.pop_front() {
                drop(here.take());
                self.perform(task)?;
                continue;
            }
            let arrival = here.as_ref().map(|(_, arrival)| arrival);
            let Some(goal) = self.next_goal(arrival) else {
                break;
            };
            let session = if goal.is_here {
                here.take().map(|(session, _)| session)
            } else {
                drop(here.take());
                let way = self.with_conditions(&goal.way);
                self.follow(&way)?
            };
            if let Some(session) = session {
                here = self.try_out(session, &goal)?;
            }
        }
        for blank in self.drawings.blank() {
            self.note(blank);
        }
        Ok(())
    }

    fn perform(&mut self, task: Task) -> Reached<()> {
        match task {
            Task::Open(conditions) => self.open(conditions),
            Task::Phones(way) => self.look_on_phones(&way),
            Task::Server(way, request) => self.try_server(&way, &request),
            Task::OldWords(way, read_at) => self.look_for_old_words(&way, read_at),
            Task::Loading(way) => self.wait_for_loading(&way),
            Task::SlowDisk(way) => self.try_slow_disk(&way),
        }
    }

    // What was not tried yet, and now and then a walk. Once all was tried, as many steps again try the
    // same after something else.
    fn next_goal(&mut self, here: Option<&Arrival>) -> Option<Goal> {
        self.walk_left = self.walk_left.saturating_sub(1);
        if self.walk_left == 0 && self.random.part() < CHANCE_OF_A_WALK {
            self.walk_left = LONGEST_WALK;
        }
        if self.walk_left == 0 {
            let next = self.map.next(here);
            if self.map.has_new {
                return next;
            }
            let more = self.steps.max(LEAST_REPEATED);
            let end = *self.ends_at.get_or_insert(self.steps + more);
            if next.is_some() || self.steps >= end {
                return next.filter(|_| self.steps < end);
            }
        }
        self.map.pick_at_random(here, &mut self.random)
    }

    fn with_conditions(&mut self, way: &Way) -> Way {
        let is_walk = self.walk_left > 0 && self.random.part() < CHANCE_OF_OTHER_CONDITIONS;
        let others = [Conditions::SlowServer, Conditions::SlowDisk];
        let at = usize::from(!self.map.uses_network || self.random.part() < 0.3);
        let conditions = Some(others[at].clone()).filter(|_| is_walk);
        Way {
            conditions: conditions.unwrap_or_else(|| way.conditions.clone()),
            ..way.clone()
        }
    }

    pub(crate) fn expect<T>(&mut self, done: Result<T, (Failure, Way)>) -> Reached<Option<T>> {
        match done {
            Ok(value) => Ok(Some(value)),
            Err((Failure::NotThere, _)) => Ok(None),
            Err((Failure::Crash(crash), way)) => {
                let found = Found::new(of_crash(&crash), Phone::Usual, way, Proof::Panic);
                self.note(found);
                Err(Crashed)
            }
        }
    }

    fn open(&mut self, conditions: Conditions) -> Reached<()> {
        self.launches += 1;
        self.steps += 1;
        net::take_asked();
        let is_soon_over = conditions == Conditions::SlowDisk;
        let launched = Session::launch(&self.run, conditions.clone(), &self.watch, false);
        let launched = launched.map_err(|failure| (failure, Way::under(conditions)));
        let Some(mut session) = self.expect(launched)? else {
            return Ok(());
        };
        let screen = self.read(&mut session)?;
        if !is_soon_over {
            self.judge(&mut session, &screen, Phone::Usual, true)?;
        }
        let rested = session
            .rest()
            .map_err(|failure| (failure, session.way.clone()));
        if self.expect(rested)?.is_some() {
            self.arrive(&mut session, None)?;
        }
        Ok(())
    }

    pub(crate) fn follow(&mut self, way: &Way) -> Reached<Option<Session>> {
        self.launches += 1;
        self.steps += 1 + way.steps.len();
        let session = Session::follow(&self.run, way, &self.watch);
        let session = self.expect(session)?;
        net::take_asked();
        Ok(session)
    }

    pub(crate) fn take(&mut self, session: &mut Session, step: &Step) -> Reached<bool> {
        self.steps += 1;
        let taken = session
            .take(step)
            .map_err(|failure| (failure, session.way.clone()));
        self.expect(taken).map(|done| done.is_some())
    }

    fn try_out(&mut self, mut session: Session, goal: &Goal) -> Reached<Option<There>> {
        let mut last = None;
        let mut novelty = Novelty::Nothing;
        for step in &goal.choice.steps {
            if !self.take(&mut session, step)? {
                break;
            }
            let arrival = self.arrive(&mut session, Some(goal.shape))?;
            novelty = novelty.max(arrival.novelty);
            last = Some(arrival);
        }
        if self.walk_left == 0 {
            self.map.note(&goal.choice, novelty);
        }
        if goal.choice.kind == Kind::Gesture {
            self.drawings.touch(goal.choice.line, &session.way);
        }
        let is_short = session.way.steps.len() < LONGEST_WAY;
        Ok(last.filter(|_| is_short).map(|arrival| (session, arrival)))
    }

    fn arrive(&mut self, session: &mut Session, from: Option<usize>) -> Reached<Arrival> {
        self.hear_requests(session);
        let screen = self.read(session)?;
        self.compare_with_first(session, &screen);
        if !session.app.is_moving() {
            self.drawings.see(&screen, &session.way);
        }
        let shape = shape_of(&screen);
        let is_new_on_phones = !shape.is_subset(&self.parts_on_phones);
        let choices = choices_on(&screen);
        let there = (shape.clone(), from);
        let arrival = self
            .map
            .arrive(there, choices, &session.way, &mut self.random);
        let is_new = arrival.novelty != Novelty::Nothing;
        if arrival.novelty == Novelty::Part {
            self.new_at = self.steps;
        }
        self.judge(session, &screen, Phone::Usual, is_new)?;
        if is_new && !session.is_late() && still_loads(&screen).is_some() {
            self.tasks.push_back(Task::Loading(session.way.clone()));
        }
        if is_new && is_new_on_phones {
            self.parts_on_phones.extend(shape);
            self.tasks.push_back(Task::Phones(session.way.clone()));
        }
        Ok(arrival)
    }

    pub(crate) fn read(&mut self, session: &mut Session) -> Reached<Screen> {
        self.hear_warnings(session);
        let read = session
            .read()
            .map_err(|failure| (failure, session.way.clone()));
        self.expect(read)?.ok_or(Crashed)
    }

    pub(crate) fn judge(
        &mut self,
        session: &mut Session,
        screen: &Screen,
        phone: Phone,
        has_colors: bool,
    ) -> Reached<()> {
        if session.app.is_moving() {
            return Ok(());
        }
        let picture = has_colors.then(|| self.take_picture(session)).transpose()?;
        for finding in rules::judge(screen, picture.as_ref()) {
            self.note(Found::new(finding, phone, session.way.clone(), Proof::Look));
        }
        Ok(())
    }

    fn take_picture(&mut self, session: &mut Session) -> Reached<Image> {
        let picture = caught(|| session.app.picture());
        let picture = picture.map_err(|crash| (Failure::Crash(crash), session.way.clone()));
        self.expect(picture)?.ok_or(Crashed)
    }

    pub(crate) fn add_to_sheet(&mut self, session: &mut Session) -> Reached<()> {
        if self.sheet.has_room() && !session.app.is_moving() {
            let picture = self.take_picture(session)?;
            self.sheet.add(picture);
        }
        Ok(())
    }

    pub(crate) fn note(&mut self, mut found: Found) {
        let effort = |Found { way, .. }: &Found| {
            let is_turned = |step: &Step| matches!(step, Step::Take(_) | Step::Turn(_));
            let is_other = way.conditions != Conditions::Good || way.steps.iter().any(is_turned);
            (is_other, way.steps.len())
        };
        let key = found.key();
        if let Some(known) = self.found.iter_mut().find(|known| known.key() == key) {
            let is_better = effort(&found) < effort(known);
            known.phones.append(&mut found.phones);
            if is_better {
                (known.way, known.proof) = (found.way, found.proof);
                known.finding = found.finding;
            }
            return;
        }
        found.after_steps = self.steps;
        found.after = self.began.elapsed();
        self.found.push(found);
        self.watch.note(self.report());
    }
}

pub(crate) fn of_crash(crash: &Crash) -> Finding {
    let Crash { message, place } = crash;
    if message.starts_with("still ") {
        return Finding {
            rule: Rule::NeverRests,
            problem: format!("the screen never comes to rest: it is {message}"),
            help: "end what moves, or have it go on with `repeat`, which costs the app no frames"
                .into(),
            frame: Rect::default(),
            place: None,
        };
    }
    Finding {
        rule: Rule::Panic,
        problem: format!("the app panics, and says: {message}"),
        help: "the last step of the test does it".into(),
        frame: Rect::default(),
        place: place.clone(),
    }
}
