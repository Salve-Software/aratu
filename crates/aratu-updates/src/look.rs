//! Looks for updates while the app runs. A thread of its own does all of it, as the app has frames to draw.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use aratu_net::{Request, Response, collect};
use aratu_patch::{List, Patch};
use aratu_ui::net::http;
use aratu_ui::{
    Headless, Signal, after, ask_outside, now, on_resume, reading, signal_per_app, spawn, unowned,
};

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::again::begin_again;
use crate::start::{Started, running, started};

const AFTER_OPENING: Duration = Duration::from_secs(5);
const BETWEEN_LOOKS: Duration = Duration::from_mins(30);
const NOTHING_THERE: [u16; 3] = [403, 404, 410];

thread_local! {
    static WAITING: Signal<Option<u32>> = signal_per_app(|| None);
    static LOOKS: Signal<bool> = signal_per_app(|| false);
}

#[derive(Serialize, Deserialize)]
struct Found {
    waiting: Option<u32>,
    is_urgent: bool,
}

#[cfg_attr(debug_assertions, track_caller)]
pub(crate) fn waiting() -> Option<u32> {
    reading(|| WAITING.with(|waiting| waiting.get()))
}

pub(crate) fn waiting_untracked() -> Option<u32> {
    WAITING.with(|waiting| waiting.get_untracked())
}

pub(crate) fn set_waiting(number: Option<u32>) {
    WAITING.with(|waiting| waiting.set(number));
}

// An app that begins again goes on with the looks that it has.
pub(crate) fn look_from_now_on() {
    if LOOKS.with(|looks| looks.get_untracked()) {
        return;
    }
    LOOKS.with(|looks| looks.set(true));
    let look_by_itself = || {
        spawn(async {
            if let Err(error) = look().await {
                eprintln!("aratu: no update: {error}");
            }
        });
    };
    let begin = move || {
        look_by_itself();
        let mut last = now();
        on_resume(move || {
            if now() - last > BETWEEN_LOOKS {
                last = now();
                look_by_itself();
            }
        });
    };
    unowned(|| after(AFTER_OPENING, move || unowned(begin)));
}

pub(crate) async fn look() -> Result<Option<u32>, Error> {
    if Headless::is_asked() {
        return Err(Error::NotForThisApp);
    }
    let found = ask_outside("an update of the app", |sender| {
        let thread = thread::Builder::new().name("aratu-updates".into());
        let _ = thread.spawn(move || sender.send(look_now()));
    });
    let Found { waiting, is_urgent } = found.await.unwrap_or(Err(Error::NotForThisApp))?;
    set_waiting(waiting);
    if is_urgent {
        begin_again()?;
    }
    Ok(waiting)
}

fn look_now() -> Result<Found, Error> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let started = started().ok_or(Error::NotForThisApp)?;
    let installed = started.disk.state().and_then(|state| state.installed);
    let list = fetch_list(started)?;
    let best = match &list {
        Some(list) => started.choose(list)?,
        None => installed,
    };
    if best != installed {
        match best {
            Some(number) => started.fetch_patch(number)?,
            None => eprintln!("aratu: the update of this app is withdrawn"),
        }
        started.disk.change(|state| state.install(best))?;
    }
    let running = running();
    started.disk.tidy(&[best, running]);
    let waiting = best.filter(|number| Some(*number) != running);
    let is_urgent = waiting
        .zip(list)
        .is_some_and(|(next, list)| list.is_urgent(running, next));
    Ok(Found { waiting, is_urgent })
}

fn fetch_list(started: &Started) -> Result<Option<List>, Error> {
    let Started { about, build, .. } = started;
    let address = about.address_of(&List::name(build));
    let answer = ask(Request::get(address).header("Cache-Control", "no-cache"))?;
    if NOTHING_THERE.contains(&answer.status) {
        return Ok(None);
    }
    let text = answer.ok()?.text().map_err(|_| Error::NotSigned)?;
    let list = List::open(&text, &about.key).map_err(|_| Error::NotSigned)?;
    Ok(Some(list).filter(|list| list.build == *build))
}

impl Started {
    fn choose(&self, list: &List) -> Result<Option<u32>, Error> {
        let chosen = self.disk.change(|state| {
            if list.made < state.list_made {
                return state.installed;
            }
            state.list_made = list.made;
            let place = state.place(|| RandomState::new().hash_one(0));
            let place = (!state.is_early).then_some(place);
            list.best(place, &state.broke)
        });
        Ok(chosen?)
    }

    fn fetch_patch(&self, number: u32) -> Result<(), Error> {
        let Self { about, build, .. } = self;
        let address = about.address_of(&List::name_of_patch(build, number));
        let packed = ask(Request::get(address))?.ok()?.body;
        let signed = about.key.unpack(&packed).map_err(|_| Error::NotSigned)?;
        let content = about.key.open(&signed).map_err(|_| Error::NotSigned)?;
        let patch = Patch::from_bytes(content).map_err(|_| Error::NotSigned)?;
        if patch.number != number || patch.build != *build {
            return Err(Error::NotSigned);
        }
        Ok(self.disk.keep_patch(number, &signed)?)
    }
}

fn ask(request: Request) -> aratu_net::Result<Response> {
    let (sender, answer) = channel();
    let answered = Box::new(move |answer| {
        let _ = sender.send(answer);
    });
    let _until_it_is_there = http()(request, collect(answered));
    let nobody_answered = |_| Err(aratu_net::Error::Unreachable);
    answer.recv().unwrap_or_else(nobody_answered)
}
