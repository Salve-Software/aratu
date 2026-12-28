//! The transfers of an app without a window, by the server, the network and the time of its test.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use aratu_ui::net::transfer;
use aratu_ui::{Sender, Task, is_online, launch_number, reply, sleep, spawn, unowned, untrack};

use crate::center::{News, Step};
use crate::engine::{Break, Outcome, Told, receiver, request_for};
use crate::patience::Patience;
use crate::record::{Id, Start};
use crate::store::Store;

const LOOK_FOR_A_NETWORK_AFTER: Duration = Duration::from_secs(1);

thread_local! {
    static TASKS: RefCell<(u32, HashMap<Id, Task>)> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut HashMap<Id, Task>) -> R) -> R {
    TASKS.with_borrow_mut(|(launch, tasks)| {
        if *launch != launch_number() {
            (*launch, *tasks) = (launch_number(), HashMap::new());
        }
        f(tasks)
    })
}

pub(crate) fn begin(start: Start, words: Sender<News>) {
    halt(start.id);
    let task = unowned(|| spawn(carry(start, words)));
    with(|tasks| tasks.insert(start.id, task));
}

pub(crate) fn halt(id: Id) {
    if let Some(task) = with(|tasks| tasks.remove(&id)) {
        task.cancel();
    }
}

async fn carry(start: Start, words: Sender<News>) {
    let store = Store::of_this_app();
    let mut patience = Patience::default();
    let tell = |step| words.send(News { start, step });
    let end = loop {
        let before = store.length_of_part(start.id);
        let Break { why, wait } = match one_try(&store, start, &words).await {
            Some(Outcome::Broke(broke)) => broke,
            Some(Outcome::Ended(end)) => break end,
            None => return,
        };
        if store.length_of_part(start.id) > before {
            patience = Patience::default();
        }
        let pause = if untrack(is_online) {
            patience.pause()
        } else {
            Some(Duration::ZERO)
        };
        let Some(pause) = pause else { break why };
        tell(Step::Waits);
        sleep(pause.max(wait.unwrap_or_default())).await;
        while !untrack(is_online) {
            sleep(LOOK_FOR_A_NETWORK_AFTER).await;
        }
    };
    store.end(start, &end);
    tell(Step::Ended(end));
    with(|tasks| tasks.remove(&start.id));
}

async fn one_try(store: &Store, start: Start, words: &Sender<News>) -> Option<Outcome> {
    let record = store.under_way(start)?;
    let (over, is_over) = reply();
    let (mut over, words) = (Some(over), words.clone());
    let tell = move |told| match told {
        Told::Moved(bytes) => {
            let step = Step::Moved(bytes);
            words.send(News { start, step });
        }
        Told::Over(outcome) => {
            if let Some(over) = over.take() {
                over.send(outcome);
            }
        }
    };
    let request = request_for(store, &record);
    let _request = transfer(request, receiver(store.clone(), &record, Box::new(tell)));
    is_over.await
}
