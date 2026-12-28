//! The transfers that the app knows, as signals, and what it hears of them.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

use aratu_ui::net::{Body, BodyPart, Error, Request, Response, Result};
use aratu_ui::{
    Headless, ReplySender, Sender, Signal, Written, ask_outside, effect, fact, is_online,
    is_played, launch_number, listen_outside_as, reply, signal, spawn, unowned, untrack,
    without_secrets,
};
use serde::{Deserialize, Serialize};

use crate::place::Place;
use crate::record::{Asked, End, Id, Kind, Record, Start};
use crate::store::{Store, failed, on_the_disk};
use crate::{Bytes, State, headless, platform};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct News {
    pub(crate) start: Start,
    pub(crate) step: Step,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Step {
    Moved(Bytes),
    Waits,
    Stopped,
    Ended(End),
}

impl News {
    fn on_a_tape() -> Written<Self> {
        let write = |news: &Self| {
            let mut news = news.clone();
            if let Step::Ended(End::Answered(answer)) = &mut news.step {
                *answer = without_secrets(answer);
            }
            serde_json::to_vec(&news).unwrap_or_default()
        };
        let read = |told: &[u8]| serde_json::from_slice(told).ok();
        Written { write, read }
    }
}

enum Wish {
    Go(Box<(Record, Option<Request>)>),
    Halt(Record),
    Forget(Record),
}

struct Known {
    record: Record,
    next: Option<Request>,
    wishes: VecDeque<Wish>,
    is_busy: bool,
    told: Option<(Signal<State>, Signal<Bytes>)>,
    waiting: Vec<ReplySender<Result<Response>>>,
}

#[derive(Default)]
struct Center {
    launch: u32,
    known: HashMap<Id, Known>,
    begun: Option<Signal<Vec<Id>>>,
    words: Option<Sender<News>>,
}

thread_local! {
    static CENTER: RefCell<Center> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Center) -> R) -> R {
    CENTER.with_borrow_mut(f)
}

fn with_known<R>(id: Id, f: impl FnOnce(&mut Known) -> R) -> Option<R> {
    with(|center| center.known.get_mut(&id).map(f))
}

// What was under way as the app ended goes on as it opens again and first asks for a transfer. It listens
// before it reads, so that nothing is lost in between.
fn open() {
    let launch = launch_number();
    if with(|center| center.launch == launch && center.begun.is_some()) {
        return;
    }
    let words = unowned(|| listen_outside_as("transfers", News::on_a_tape(), hear));
    if let Some(words) = words.clone().filter(|_| !Headless::is_asked()) {
        platform::listen(words);
    }
    if !Headless::is_asked() && !are_carried_by_the_system() {
        let is_real = is_real();
        let follow = move || {
            let is_there = is_online();
            if is_real {
                platform::network_changed(is_there);
            }
        };
        unowned(|| effect(follow));
    }
    let (records, leaving) = Store::of_this_app().read_all();
    if is_real() {
        for id in leaving {
            platform::halt(id, reply().0);
        }
    }
    let begun = records.iter().map(Record::id).collect();
    let going = records.iter().filter(|record| record.is_under_way());
    let going: Vec<Record> = going.cloned().collect();
    let known = records
        .into_iter()
        .map(|record| (record.id(), Known::new(record)));
    let known = known.collect();
    with(|center| {
        *center = Center {
            launch,
            known,
            begun: Some(unowned(|| signal(begun))),
            words,
        };
    });
    if !going.is_empty() {
        go_on(going);
    }
}

fn is_real() -> bool {
    !Headless::is_asked() && !is_played()
}

fn go_on(records: Vec<Record>) {
    if Headless::is_asked() {
        return records.iter().for_each(rehearse);
    }
    let is_real = is_real();
    let begin = move || records.iter().filter(|_| is_real).for_each(platform::begin);
    unowned(|| spawn(async move { on_the_disk(begin).await }));
}

fn rehearse(record: &Record) {
    if let Some(words) = with(|center| center.words.clone()) {
        headless::begin(record.start(), words);
    }
}

impl Known {
    fn new(record: Record) -> Self {
        Self {
            next: None,
            wishes: VecDeque::new(),
            is_busy: false,
            told: None,
            waiting: Vec::new(),
            record,
        }
    }

    // An app may have thousands of files, and each looks at the disk.
    fn told(&mut self) -> (Signal<State>, Signal<Bytes>) {
        *self.told.get_or_insert_with(|| {
            let state = state_of(&self.record);
            let bytes = bytes_of(&self.record, &state);
            unowned(|| (signal(state), signal(bytes)))
        })
    }
}

fn is_file_there(record: &Record) -> bool {
    matches!(&record.kind, Kind::Download(place) if place.length().is_some())
}

fn state_of(record: &Record) -> State {
    match &record.end {
        Some(End::Answered(answer)) if !answer.is_ok() => {
            State::Failed(Error::Status(answer.status))
        }
        Some(End::Failed(error)) => State::Failed(error.clone()),
        Some(End::Answered(_)) if record.kind == Kind::Upload => State::Done,
        None if record.is_wanted => State::Waiting,
        None if record.number > 0 => State::Stopped,
        _ if is_file_there(record) => State::Done,
        _ => State::Idle,
    }
}

// It has the part of a file that is there then, and says how much that is. It waits for a network by itself.
fn are_carried_by_the_system() -> bool {
    let question = || "the system carries transfers".into();
    fact(question, || cfg!(target_os = "ios"))
}

fn bytes_of(record: &Record, state: &State) -> Bytes {
    if *state == State::Done {
        return record.all_of_it();
    }
    if record.kind == Kind::Upload || are_carried_by_the_system() {
        return record.bytes;
    }
    let there = || Store::of_this_app().length_of_part(record.id());
    Bytes {
        done: fact(|| format!("part of {}", record.name), there),
        ..record.bytes
    }
}

pub(crate) fn describe(name: String, kind: Kind, request: Request) -> Id {
    open();
    let id = Id::of(&name);
    let is_known = with_known(id, |known| known.next = Some(request.clone())).is_some();
    if !is_known {
        let mut known = Known::new(Record::new(name, kind, Asked::of(&request, None)));
        known.next = Some(request);
        with(|center| center.known.insert(id, known));
    }
    id
}

pub(crate) fn all() -> Vec<Id> {
    open();
    let begun = with(|center| center.begun);
    begun.map_or_else(Vec::new, |begun| begun.get())
}

pub(crate) fn name(id: Id) -> String {
    with_known(id, |known| known.record.name.clone()).unwrap_or_default()
}

pub(crate) fn change(id: Id, change: impl FnOnce(&mut Record)) {
    with_known(id, |known| change(&mut known.record));
}

pub(crate) fn state(id: Id) -> State {
    let told = with_known(id, Known::told);
    told.map_or(State::Idle, |(state, _)| state.get())
}

pub(crate) fn bytes(id: Id) -> Bytes {
    let told = with_known(id, Known::told);
    told.map_or_else(Bytes::default, |(_, bytes)| bytes.get())
}

pub(crate) fn answer(id: Id) -> Option<Response> {
    state(id);
    let answer = with_known(id, |known| match &mut known.record.end {
        Some(End::Answered(answer)) => {
            if answer.body.is_empty() {
                answer.body = Store::of_this_app().body_of_answer(id);
            }
            Some(answer.clone())
        }
        _ => None,
    });
    answer.flatten()
}

fn tell(id: Id, state: State, bytes: Option<Bytes>) {
    let Some((own_state, own_bytes)) = with_known(id, Known::told) else {
        return;
    };
    if let Some(bytes) = bytes {
        own_bytes.set(bytes);
    }
    if own_state.get_untracked() != state {
        own_state.set(state);
    }
}

fn wish(id: Id, wish: Wish) {
    let was_busy = with_known(id, |known| {
        known.wishes.push_back(wish);
        std::mem::replace(&mut known.is_busy, true)
    });
    if was_busy != Some(false) {
        return;
    }
    let next = move || {
        let next = with_known(id, |known| {
            let next = known.wishes.pop_front();
            known.is_busy = next.is_some();
            next
        });
        next.flatten()
    };
    unowned(|| {
        spawn(async move {
            while let Some(wish) = next() {
                fulfil(id, wish).await;
            }
        })
    });
}

async fn fulfil(id: Id, wish: Wish) {
    match wish {
        Wish::Go(asked) => {
            let (start, is_real) = (asked.0.start(), is_real());
            let kept = on_the_disk(move || {
                let kept = keep(asked.0, asked.1);
                kept.iter().filter(|_| is_real).for_each(platform::begin);
                kept
            });
            match kept.await {
                Ok(record) => {
                    with_known(id, |known| known.record.bytes = record.bytes);
                    if Headless::is_asked() {
                        rehearse(&record);
                    }
                }
                Err(error) => {
                    let end = failed("the transfer cannot be kept", &error);
                    let step = Step::Ended(end);
                    hear(News { start, step });
                }
            }
        }
        Wish::Halt(record) => {
            let start = record.start();
            let change = |record: &mut Record| record.is_wanted = false;
            on_the_disk(move || Store::of_this_app().change(start, change)).await;
            halt(id).await;
            let is_real = is_real();
            on_the_disk(move || {
                if is_real {
                    platform::tidy(record.terms());
                }
            })
            .await;
        }
        Wish::Forget(record) => {
            on_the_disk(move || Store::of_this_app().begin_to_forget(id)).await;
            halt(id).await;
            let is_real = is_real();
            on_the_disk(move || {
                Store::of_this_app().forget(&record);
                if is_real {
                    platform::tidy(record.terms());
                }
            })
            .await;
        }
    }
}

// What is there of a file stays, unless it is of another place now.
fn keep(mut record: Record, request: Option<Request>) -> io::Result<Record> {
    let store = Store::of_this_app();
    let id = record.id();
    let before = store.read(id);
    if let Some(request) = request {
        let asked = Asked::of(&request, None);
        let is_another = |before: &Record| !before.asked.is_of_the_same_place(&asked);
        if before.as_ref().is_none_or(is_another) {
            store.remove_files(id);
        }
        record.asked.body = keep_body(&store, id, request)?;
        record.asked = Asked {
            body: record.asked.body,
            ..asked
        };
    }
    if record.kind == Kind::Upload {
        let body = record.asked.body.as_ref();
        let about = body.and_then(|body| fs::metadata(body.path()).ok());
        record.bytes = Bytes {
            done: 0,
            whole: about.map(|about| about.len()),
        };
    } else if let Some(before) = before {
        (record.version, record.bytes) = (before.version, before.bytes);
    }
    store.put(record.clone())?;
    Ok(record)
}

// A form goes into one file, as the system sends no other, and as the app may end before it is sent.
fn keep_body(store: &Store, id: Id, mut request: Request) -> io::Result<Option<Place>> {
    let body = request.take_body().map_err(io::Error::other)?;
    Ok(match body.parts() {
        [] => None,
        [BodyPart::File(path, _)] => Some(Place::of(path)),
        _ => Some(Place::of(&composed(store.body(id), body)?)),
    })
}

fn composed(path: PathBuf, mut body: Body) -> io::Result<PathBuf> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(&path)?;
    let (mut buffer, mut written) = (vec![0; 64 << 10], 0);
    loop {
        let count = body
            .read_at(written, &mut buffer)
            .map_err(io::Error::other)?;
        if count == 0 {
            file.sync_all()?;
            return Ok(path);
        }
        file.write_all(&buffer[..count])?;
        written += count as u64;
    }
}

async fn halt(id: Id) {
    let ask = |over: ReplySender<()>| {
        if Headless::is_asked() {
            headless::halt(id);
            over.send(());
        } else {
            platform::halt(id, over);
        }
    };
    ask_outside("stop a transfer", ask).await;
}

pub(crate) fn start(id: Id) {
    if !matches!(
        untrack(|| state(id)),
        State::Idle | State::Stopped | State::Failed(_)
    ) {
        return;
    }
    let number = with(|center| {
        let numbers = center.known.values().map(|known| known.record.number);
        numbers.max().unwrap_or_default() + 1
    });
    let asked = with_known(id, |known| {
        let record = &mut known.record;
        if record.number == 0 {
            record.number = number;
        }
        record.times_started += 1;
        (record.is_wanted, record.end) = (true, None);
        (record.clone(), known.next.clone())
    });
    let Some(asked) = asked else { return };
    if let Some(begun) = with(|center| center.begun)
        && !begun.with_untracked(|begun| begun.contains(&id))
    {
        begun.update(|begun| begun.push(id));
    }
    tell(id, State::Waiting, None);
    wish(id, Wish::Go(Box::new(asked)));
}

pub(crate) fn stop(id: Id) {
    if !matches!(untrack(|| state(id)), State::Waiting | State::Going) {
        return;
    }
    let record = with_known(id, |known| {
        known.record.is_wanted = false;
        known.record.clone()
    });
    tell(id, State::Stopped, None);
    if let Some(record) = record {
        wish(id, Wish::Halt(record));
    }
}

pub(crate) fn remove(id: Id) {
    let before = with_known(id, |known| {
        let before = known.record.clone();
        let asked = before.asked.clone();
        known.record = Record {
            times_started: before.times_started,
            title: before.title.clone(),
            is_unmetered: before.is_unmetered,
            ..Record::new(before.name.clone(), before.kind.clone(), asked)
        };
        known.waiting.clear();
        before
    });
    let Some(before) = before else { return };
    tell(id, State::Idle, Some(Bytes::default()));
    if let Some(begun) = with(|center| center.begun) {
        begun.update(|begun| begun.retain(|other| *other != id));
    }
    wish(id, Wish::Forget(before));
}

fn hear(News { start, step }: News) {
    let id = start.id;
    let is_of_now = with_known(id, |known| {
        known.record.start() == start && known.record.is_under_way()
    });
    if is_of_now != Some(true) {
        return;
    }
    let end = match step {
        Step::Moved(bytes) => return tell(id, State::Going, Some(bytes)),
        Step::Waits => return tell(id, State::Waiting, None),
        Step::Stopped => {
            with_known(id, |known| known.record.is_wanted = false);
            return tell(id, State::Stopped, None);
        }
        Step::Ended(end) => end,
    };
    let told = with_known(id, |known| {
        known.record.end = Some(end);
        (known.record.clone(), std::mem::take(&mut known.waiting))
    });
    let Some((record, waiting)) = told else {
        return;
    };
    if let (true, Kind::Download(place)) = (record.is_done(), &record.kind) {
        place.note();
    }
    let state = state_of(&record);
    let all = (state == State::Done).then(|| record.all_of_it());
    tell(id, state.clone(), all);
    for sender in waiting {
        sender.send(result(id, &state));
    }
}

fn result(id: Id, state: &State) -> Result<Response> {
    match state {
        State::Failed(error) => Err(error.clone()),
        _ => Ok(untrack(|| answer(id)).unwrap_or_default()),
    }
}

pub(crate) async fn finished(id: Id) -> Result<Response> {
    let state = untrack(|| state(id));
    if matches!(state, State::Done | State::Failed(_)) {
        return result(id, &state);
    }
    let (sender, end) = reply();
    with_known(id, |known| known.waiting.push(sender));
    let given_up = || Err(Error::Other("the transfer was removed".into()));
    end.await.unwrap_or_else(given_up)
}
