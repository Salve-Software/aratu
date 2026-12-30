//! What the phone did not keep, or does not give back, for an app that wants to know.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

use aratu_ui::{
    Ignorable, Sender, is_played, launch_number, listen_outside, on_cleanup, owner, unowned,
    untrack,
};
use serde::{Deserialize, Serialize};

/// Why the phone does not keep a value, or does not give it back. No part of the value is in it, so
/// `error.to_string()` can go to a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageError {
    pub kind: StorageErrorKind,
    /// What `secret` or `persisted` was called with.
    pub key: String,
    pub reason: String,
}

/// What went wrong with a value that an app keeps on the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StorageErrorKind {
    /// The signal of a `secret` has changed, and the next start of the app finds what was there before.
    SecretNotKept,
    /// A `secret` is `None` because the phone does not give it back. Do not delete it for that.
    SecretNotRead,
    /// The signal of a `persisted` value has changed, and the next start finds what was there before.
    ValueNotKept,
    /// A `persisted` value begins with its initial one, although there may be another on the phone.
    ValueNotRead,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { kind, key, reason } = self;
        let (what, problem) = match kind {
            StorageErrorKind::SecretNotKept => ("change of the secret", "is not kept"),
            StorageErrorKind::SecretNotRead => ("secret", "cannot be read"),
            StorageErrorKind::ValueNotKept => ("change of", "is not kept"),
            StorageErrorKind::ValueNotRead => ("value of", "cannot be read"),
        };
        write!(f, "the {what} {key:?} {problem}: {reason}")
    }
}

impl std::error::Error for StorageError {}

type Handler = Rc<RefCell<dyn FnMut(&StorageError)>>;

#[derive(Default)]
struct Hearing {
    launch: u32,
    handlers: Vec<Handler>,
    handler_of_run: Option<Handler>,
    is_open: bool,
    door: Option<Sender<StorageError>>,
    untold: Vec<StorageError>,
    known: BTreeSet<(StorageErrorKind, String)>,
}

impl Hearing {
    fn all_handlers(&self) -> Vec<Handler> {
        let all = self.handlers.iter().chain(&self.handler_of_run);
        all.cloned().collect()
    }
}

thread_local! {
    static HEARING: RefCell<Hearing> = RefCell::default();
}

fn with_hearing<R>(f: impl FnOnce(&mut Hearing) -> R) -> R {
    let launch = launch_number();
    HEARING.with_borrow_mut(|hearing| {
        if hearing.launch != launch {
            *hearing = Hearing {
                launch,
                ..Hearing::default()
            };
        }
        f(hearing)
    })
}

/// Calls `handler` when the phone does not keep a `secret` or a `persisted` value, or does not give it back, until
/// its scope ends. It is told once, until it works again. In `run`, it hears of the work of `on_refresh` too.
pub fn on_storage_error<R: Ignorable>(mut handler: impl FnMut(&StorageError) -> R + 'static) {
    let handler: Handler = Rc::new(RefCell::new(move |error: &StorageError| {
        handler(error);
    }));
    if owner().is_none() {
        let _replaced = with_hearing(|hearing| hearing.handler_of_run.replace(handler));
    } else {
        with_hearing(|hearing| hearing.handlers.push(Rc::clone(&handler)));
        on_cleanup(move || {
            with_hearing(|hearing| hearing.handlers.retain(|it| !Rc::ptr_eq(it, &handler)));
        });
    }
    if with_hearing(|hearing| !std::mem::replace(&mut hearing.is_open, true)) {
        let door = unowned(|| listen_outside("storage error", hear));
        with_hearing(|hearing| hearing.door = door);
    }
    send_untold();
}

fn send_untold() {
    let (door, untold) = with_hearing(|hearing| {
        let door = hearing.door.clone();
        let door = door.filter(|_| !hearing.all_handlers().is_empty());
        let untold = door.as_ref().map(|_| std::mem::take(&mut hearing.untold));
        (door, untold.unwrap_or_default())
    });
    for (door, error) in door.iter().cycle().zip(untold) {
        door.send(error);
    }
}

fn hear(error: StorageError) {
    let handlers = with_hearing(|hearing| hearing.all_handlers());
    if handlers.is_empty() {
        return with_hearing(|hearing| hearing.untold.push(error));
    }
    for handler in handlers {
        untrack(|| (handler.borrow_mut())(&error));
    }
}

// An app that is played again hears of it from its tape.
pub(crate) fn tell(kind: StorageErrorKind, key: &str, reason: &str) {
    let is_new = with_hearing(|hearing| hearing.known.insert((kind, key.to_owned())));
    if !is_new || is_played() {
        return;
    }
    let error = StorageError {
        kind,
        key: key.to_owned(),
        reason: reason.to_owned(),
    };
    eprintln!("aratu: {error}");
    with_hearing(|hearing| hearing.untold.push(error));
    send_untold();
}

pub(crate) fn note(kind: StorageErrorKind, key: &str, kept: Result<(), String>) {
    match kept {
        Ok(()) => {
            with_hearing(|hearing| hearing.known.remove(&(kind, key.to_owned())));
        }
        Err(reason) => tell(kind, key, &reason),
    }
}

pub(crate) fn known(kind: StorageErrorKind) -> Vec<String> {
    with_hearing(|hearing| {
        let of_kind = hearing.known.iter().filter(|(known, _)| *known == kind);
        of_kind.map(|(_, key)| key.clone()).collect()
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use aratu_ui::{Config, Element, Error, Headless, Signal, column, show, signal, text};

    use super::StorageErrorKind::{SecretNotKept, SecretNotRead, ValueNotKept, ValueNotRead};
    use super::*;
    use crate::{persisted, refuse_storage, secret};

    type Told = Signal<Vec<String>>;

    const REFUSED: &str = "the phone of this test refuses it";

    fn run(root: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
        aratu_ui::run(Config::default(), root)
    }

    fn note(told: Told) {
        on_storage_error(move |error| told.update(|told| told.push(error.to_string())));
    }

    fn boat() -> Element {
        let (token, speed) = (secret("token"), persisted("speed", 3));
        let sign_in = move || token.update(|it| it.get_or_insert_default().push('!'));
        let faster = move || speed.update(|speed| *speed += 1);
        column()
            .child(text(move || format!("signed in {:?}", token.get())))
            .child(text(move || format!("{} knots", speed.get())))
            .child(text("Sign in").padding(40.0).on_tap(sign_in))
            .child(text("Faster").padding(40.0).on_tap(faster))
    }

    fn told_boat(told: Told) -> Result<(), Error> {
        run(move || {
            note(told);
            boat()
        })
    }

    fn tap(app: &mut Headless, button: &str) {
        app.tap(button);
        app.advance(0.3);
        app.settle();
    }

    #[test]
    fn an_app_hears_once_of_what_is_not_kept_and_leaving_it_tries_again() {
        let told = signal(Vec::new());
        let mut app = Headless::launch(|| told_boat(told));
        tap(&mut app, "Sign in");
        assert_eq!(told.with_untracked(Vec::len), 0);
        refuse_storage(true);
        for button in ["Sign in", "Faster", "Sign in", "Faster"] {
            tap(&mut app, button);
        }
        let expected = [
            format!("the change of the secret \"token\" is not kept: {REFUSED}"),
            format!("the change of \"speed\" is not kept: {REFUSED}"),
        ];
        assert_eq!(told.get_untracked(), expected);
        refuse_storage(false);
        app.relaunch(|| run(boat));
        assert_eq!(app.read()[..2], ["signed in Some(\"!!!\")", "5 knots"]);
    }

    #[test]
    fn it_hears_again_of_what_was_kept_in_between() {
        let told = signal(Vec::new());
        let mut app = Headless::launch(|| told_boat(told));
        for is_refused in [true, false, true] {
            refuse_storage(is_refused);
            tap(&mut app, "Sign in");
            tap(&mut app, "Faster");
        }
        assert_eq!(told.with_untracked(Vec::len), 4);
    }

    #[test]
    fn what_cannot_be_read_is_told_and_nothing_is_written_over_it() {
        let told = signal(Vec::new());
        let mut app = Headless::launch(|| run(boat));
        tap(&mut app, "Sign in");
        tap(&mut app, "Faster");
        refuse_storage(true);
        app.relaunch(|| told_boat(told));
        assert_eq!(app.read()[..2], ["signed in None", "3 knots"]);
        app.settle();
        let file = "the file of all the values cannot be read";
        let expected = [
            format!("the secret \"token\" cannot be read: {REFUSED}"),
            format!("the value of \"speed\" cannot be read: {file}: {REFUSED}"),
        ];
        assert_eq!(told.get_untracked(), expected);
        refuse_storage(false);
        tap(&mut app, "Faster");
        let is_not_kept = format!("the change of \"speed\" is not kept: {file}: {REFUSED}");
        assert_eq!(told.with_untracked(|told| told[2].clone()), is_not_kept);
        app.relaunch(|| run(boat));
        assert_eq!(app.read()[..2], ["signed in Some(\"!\")", "4 knots"]);
    }

    #[test]
    fn errors_wait_for_who_hears_of_them() {
        let (told, is_heard) = (signal(Vec::new()), signal(false));
        let mut app = Headless::launch(|| {
            run(move || {
                let listener = move || {
                    note(told);
                    text("Heard")
                };
                column().child(boat()).child(show(is_heard, listener))
            })
        });
        refuse_storage(true);
        tap(&mut app, "Sign in");
        is_heard.set(true);
        app.settle();
        assert_eq!(told.with_untracked(Vec::len), 1);
        is_heard.set(false);
        app.settle();
        tap(&mut app, "Faster");
        assert_eq!(told.with_untracked(Vec::len), 1);
        is_heard.set(true);
        app.settle();
        assert_eq!(told.with_untracked(Vec::len), 2);
    }

    #[test]
    fn a_handler_in_run_hears_also_of_work_that_nobody_sees() {
        let told = signal(Vec::new());
        let heard = move || {
            on_storage_error(|_| panic!("the later one of `run` is in its place"));
            note(told);
            run(boat)
        };
        let mut app = Headless::launch(heard);
        refuse_storage(true);
        let look = || Some(async { assert_eq!(secret("token").get(), None) });
        app.work_unseen(heard, look);
        assert_eq!(told.with_untracked(Vec::len), 1);
        app.relaunch(heard);
        app.settle();
        assert_eq!(told.with_untracked(Vec::len), 3);
    }

    #[test]
    fn no_part_of_a_value_is_told() {
        let told = signal(Vec::new());
        let of_ana = || persisted("name", "Ana".to_owned()).set("Bia".into());
        let mut app = Headless::launch(|| run(move || text("Name").on_tap(of_ana)));
        tap(&mut app, "Name");
        app.relaunch(|| {
            run(move || {
                on_storage_error(move |error| told.update(|told| told.push(error.clone())));
                persisted("name", 7);
                let board = persisted("board", HashMap::<(u8, u8), u8>::new());
                let move_piece = move || board.update(|board| board.extend([((1, 2), 3)]));
                text("Move").on_tap(move_piece)
            })
        });
        tap(&mut app, "Move");
        let error = |kind, key: &str, reason: &str| StorageError {
            kind,
            key: key.into(),
            reason: reason.into(),
        };
        let type_of_now = "it is not of the type that the app has now";
        let expected = [
            error(ValueNotRead, "name", type_of_now),
            error(ValueNotKept, "board", "it cannot be written as JSON"),
        ];
        assert_eq!(told.get_untracked(), expected);
        assert!(SecretNotRead != SecretNotKept);
    }
}
