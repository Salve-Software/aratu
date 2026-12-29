//! Apps that are used in real time on this thread, and played again from the tape of it.

mod another_version;
mod costs;
mod endings;
mod private;
#[cfg(target_vendor = "apple")]
mod servers;
mod session_file;
mod story;
mod work;

use std::time::Duration;

use aratu_shell::{Error, Input, Pointer};

use crate::headless::live::tape_live;
use crate::{Element, Replay, column, list_of, row, run, signal, text, text_input};

const POINTER: Pointer = Pointer::Touch(1);

fn tap(at: u64, x: f32, y: f32) -> [(Duration, Input); 2] {
    let time = Duration::from_millis;
    [
        (
            time(at),
            Input::Down {
                x,
                y,
                pointer: POINTER,
            },
        ),
        (
            time(at + 20),
            Input::Up {
                x,
                y,
                pointer: POINTER,
            },
        ),
    ]
}

fn letters(at: u64, letters: &str) -> (Duration, Input) {
    (Duration::from_millis(at), Input::Text(letters.into()))
}

fn used(
    app: impl FnOnce() -> Result<(), Error>,
    done: impl IntoIterator<Item = (Duration, Input)>,
    millis: u64,
) -> Vec<u8> {
    let done = done.into_iter().collect();
    tape_live([300.0, 400.0], done, Duration::from_millis(millis), app).tape
}

fn shop(names: &'static [&'static str]) -> Element {
    let items = signal(
        names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>(),
    );
    let typed = signal(String::new());
    let add = move || items.update(|items| items.push(format!("Item {}", items.len())));
    let write = move |name: &str| {
        items.update(|items| items.push(name.to_owned()));
        typed.set(String::new());
    };
    let item = move |name: crate::Signal<String>| {
        let own = name.get_untracked();
        let remove = move || items.update(|items| items.retain(|item| *item != own));
        row()
            .height(40.0)
            .child(text(move || name.get()).flex(1.0))
            .child(text("Remove").on_tap(remove))
    };
    column()
        .fill()
        .child(text("Add").height(40.0).on_tap(add))
        .child(
            text_input(typed)
                .placeholder("Name")
                .height(40.0)
                .on_submit(write),
        )
        .child(list_of(items, String::clone, item).flex(1.0))
}

fn shop_app() -> Result<(), Error> {
    run(crate::Config::default(), || shop(&["Milk", "Bread", "Tea"]))
}

fn played(tape: &[u8], app: impl Fn() -> Result<(), Error> + 'static) -> Replay {
    let mut replay = Replay::of(tape, app).expect("a tape");
    replay.play();
    replay
}
