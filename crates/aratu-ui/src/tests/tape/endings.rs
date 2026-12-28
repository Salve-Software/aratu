//! Apps whose code is replaced as they are used.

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
    replay.go_to(Duration::from_millis(20));
    assert_eq!(
        replay.read(),
        ["Again 2", "New code"],
        "with what the first one kept"
    );
    replay.play();
    assert_eq!(replay.read(), ["Again 3", "New code"]);
    assert_eq!(replay.difference(), None);
}
