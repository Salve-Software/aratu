//! Sessions in a file, as an app that is shipped keeps them.

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;

use super::*;
use crate::{Config, end_session, from_outside, listen, record_session};

// Another thread writes it.
fn written(file: &Path) -> usize {
    let length = || fs::metadata(file).map_or(0, |about| about.len());
    let mut before = u64::MAX;
    while before != length() {
        before = length();
        thread::sleep(Duration::from_millis(50));
    }
    before as usize
}

#[test]
fn a_session_in_a_file_is_that_of_the_app() {
    let file = std::env::temp_dir().join(format!("session-{}.aratu", std::process::id()));
    let own = file.clone();
    let run_and_record = move || {
        record_session(&own).expect("a file");
        shop_app()
    };
    let done = tap(60, 20.0, 20.0).into_iter().collect();
    let lived = tape_live(
        [300.0, 400.0],
        done,
        Duration::from_millis(200),
        run_and_record,
    );
    assert!(
        lived.read.iter().any(|read| read.starts_with("Item 3")),
        "{:?}",
        lived.read
    );
    assert!(written(&file) > 300);
    let mut replay = Replay::open(&file, shop_app);
    replay.play();
    assert!(replay.find("Item 3").is_some());
    assert_eq!(replay.difference(), None);
    fs::remove_file(file).expect("the file of this test");
}

#[test]
fn an_app_goes_on_after_the_end_of_its_session() {
    let app = || {
        run(Config::default(), || {
            let heard = signal(0);
            let (on_end, end) = channel();
            let teller = listen(move |step: i32| {
                heard.update(|heard| *heard += step);
                if heard.get_untracked() == 10 {
                    end_session();
                    let _ = on_end.send(());
                }
            });
            thread::spawn(move || {
                (0..10).for_each(|_| teller.send(1));
                let _ = end.recv();
                (0..10).for_each(|_| teller.send(1));
            });
            text(move || format!("heard {}", heard.get()))
        })
    };
    let lived = tape_live([300.0, 400.0], Vec::new(), Duration::from_millis(500), app);
    assert_eq!(lived.read, ["heard 20 "]);
    let replay = played(&lived.tape, app);
    assert_eq!(replay.read(), ["heard 10"]);
}

#[test]
fn what_an_app_finds_out_by_itself_is_the_same_again() {
    thread_local! { static DICE: Cell<u32> = const { Cell::new(0) }; }
    let throw = || {
        DICE.set(DICE.get() + 1);
        DICE.get()
    };
    let app = move || {
        run(Config::default(), move || {
            let thrown = signal(from_outside(throw));
            let again = move || thrown.set(from_outside(throw));
            text(move || format!("thrown {}", thrown.get()))
                .height(40.0)
                .on_tap(again)
        })
    };
    let done = [40, 100].into_iter().flat_map(|at| tap(at, 10.0, 20.0));
    let lived = tape_live(
        [300.0, 400.0],
        done.collect(),
        Duration::from_millis(200),
        app,
    );
    assert_eq!(lived.read, ["thrown 3 "]);
    let replay = played(&lived.tape, app);
    assert_eq!(replay.read(), ["thrown 3"]);
    assert_eq!(replay.difference(), None);
}
