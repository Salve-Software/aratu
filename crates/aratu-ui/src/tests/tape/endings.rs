//! Apps whose code is replaced as they are used, and apps that panic.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::{Config, reload, saved};

fn counter(name: &'static str) -> Element {
    let count = saved("count", 0);
    let add = move || count.update(|count| *count += 1);
    let replace = || reload(second_version, |done| done.expect("a version that works"));
    column()
        .child(
            text(move || format!("{name} {}", count.get()))
                .height(40.0)
                .on_tap(add),
        )
        .child(text("New code").height(40.0).on_tap(replace))
}

fn second_app() -> Result<(), Error> {
    run(Config::default(), || counter("Again"))
}

fn second_version() -> Result<(), String> {
    second_app().map_err(|error| error.to_string())
}

#[test]
fn a_new_version_of_the_code_begins_another_session() {
    let done = [(40, 20.0), (100, 20.0), (180, 60.0), (300, 20.0)];
    let done = done.into_iter().flat_map(|(at, y)| tap(at, 20.0, y));
    let first_app = || run(Config::default(), || counter("First"));
    let tape = used(first_app, done, 420);
    let mut replay = Replay::of(&tape, second_app).expect("a tape");
    while replay.read().is_empty() {
        assert!(replay.step(), "it shows something");
    }
    assert_eq!(
        replay.read(),
        ["Again 2", "New code"],
        "with what the first one kept"
    );
    replay.play();
    assert_eq!(replay.read(), ["Again 3", "New code"]);
    assert_eq!(replay.difference(), None);
}

#[test]
fn a_session_that_ends_with_a_panic_does_so_again() {
    let app = || {
        run(Config::default(), || {
            let taps = signal(0);
            let tap = move || {
                taps.update(|taps| *taps += 1);
                assert!(taps.get_untracked() < 2, "the second tap is too much");
            };
            text(move || format!("{} taps", taps.get()))
                .height(40.0)
                .on_tap(tap)
        })
    };
    let done = [40, 120, 200]
        .into_iter()
        .flat_map(|at| tap(at, 10.0, 20.0));
    let lived = tape_live(
        [300.0, 400.0],
        done.collect(),
        Duration::from_millis(300),
        app,
    );
    assert!(lived.panicked);
    let told = std::cell::RefCell::new(Vec::new());
    let mut replay = Replay::of(&lived.tape, app).expect("a tape");
    let played = catch_unwind(AssertUnwindSafe(|| {
        replay.tell(|event, _| told.borrow_mut().push(event.what.clone()));
    }));
    assert!(played.is_err());
    let told = told.take();
    assert!(told[1].starts_with("taps the text \"0 taps\""), "{told:?}");
    assert_eq!(
        told.last().map(String::as_str),
        Some("panics, as it did in the session")
    );
    std::mem::forget(replay);
}
