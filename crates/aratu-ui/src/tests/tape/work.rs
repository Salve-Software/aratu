//! What an app does on other threads, in a session and in a test.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Waker};
use std::{env, fs, process};

use super::*;
use crate::background::wait_until_done;
use crate::system::{System, system};
use crate::tape;
use crate::tape::findings::Answer;
use crate::tape::moments::Told;
use crate::{
    Config, Headless, Locale, Moment, background, folder_of_test, from_outside, local_time, locale,
    note_folder, settled, spawn, tape_live_until,
};

fn folder_of_user() -> PathBuf {
    env::temp_dir().join(format!("aratu-diary-{}", process::id()))
}

fn folder() -> PathBuf {
    folder_of_test().map_or_else(
        || {
            note_folder("data", &folder_of_user());
            folder_of_user()
        },
        |folder| folder.join("data"),
    )
}

fn write_a_line() -> String {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let file = folder().join("diary.txt");
    let before = fs::read_to_string(&file).unwrap_or_default();
    let number = from_outside(|| LAST.fetch_add(1, Ordering::Relaxed));
    let line = format!("{before} {number}");
    fs::write(file, &line).expect("a folder to write in");
    let time = Moment::now().unix_millis();
    format!("{line}, {time}, {:?}", local_time())
}

fn diary() -> Result<(), Error> {
    run(Config::default(), || {
        let told = signal(String::new());
        let write = move || {
            spawn(async move {
                for _ in 0..3 {
                    told.set(background(write_a_line).await);
                }
            });
        };
        text(move || told.get()).height(40.0).on_tap(write)
    })
}

#[test]
fn what_work_finds_is_the_same_again() {
    fs::create_dir_all(folder_of_user()).expect("a folder of this test");
    let diary_of_user = folder_of_user().join("diary.txt");
    fs::write(&diary_of_user, "Low tide").expect("the file of this test");
    let length = Duration::from_secs(1);
    let done = tap(40, 10.0, 20.0).into();
    let lived = tape_live([300.0, 400.0], done, length, diary);
    assert!(
        lived.read[0].starts_with("Low tide 0 1 2, "),
        "{:?}",
        lived.read
    );

    let replay = played(&lived.tape, diary);
    assert_eq!(replay.read(), [lived.read[0].trim()]);
    assert_eq!(replay.difference(), None);
    let left = fs::read_to_string(diary_of_user).expect("the file of this test");
    assert_eq!(
        left, "Low tide 0 1 2",
        "a session is not played in the folder of the user"
    );
    fs::remove_dir_all(folder_of_user()).expect("the folder of this test");
}

#[test]
fn work_is_done_on_the_system_of_the_session() {
    let app = || {
        run(Config::default(), || {
            let told = signal(String::new());
            spawn(async move { told.set(format!("{:?}", background(system).await)) });
            text(move || told.get())
        })
    };
    let tape = used(app, [], 300);
    assert_eq!(played(&tape, app).read(), ["Desktop"]);
    let own = format!("\"system\":\"{}\"", env::consts::OS);
    let line = tape.iter().position(|byte| *byte == b'\n').expect("a line");
    let first = String::from_utf8(tape[..line].to_vec()).expect("a text");
    assert!(first.contains(&own), "{first}");
    let of_android = first.replace(&own, "\"system\":\"android\"");
    let tape = [of_android.as_bytes(), &tape[line..]].concat();
    assert_eq!(
        played(&tape, app).read(),
        [format!("{:?}", System::Android)]
    );
}

fn language_of_work_in_a_session_of(tag: &str) -> String {
    let Locale {
        tag,
        months,
        weekdays,
        first_weekday,
        uses_24_hours,
    } = Locale::from(tag);
    let told = (tag, (months, weekdays), first_weekday, uses_24_hours);
    let answer = Answer {
        work: 1,
        question: "locale".into(),
        json: serde_json::to_vec(&told).expect("texts and numbers"),
    };
    let told = Told {
        answers: vec![answer],
        ..Told::default()
    };
    tape::play();
    tape::learn(&told, Path::new(""));
    let mut work = pin!(background(|| locale().tag));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(work.as_mut().poll(&mut cx).is_pending());
    wait_until_done(Duration::from_secs(10));
    tape::let_in_what_is_made();
    let made = work.as_mut().poll(&mut cx);
    tape::stop();
    let Poll::Ready(tag) = made else {
        panic!("the work is done")
    };
    tag
}

#[test]
fn what_waited_for_the_app_to_stand_still_comes_at_the_same_time_again() {
    let is_told = Rc::new(Cell::new(false));
    let tells = Rc::clone(&is_told);
    let app = move || {
        let tells = Rc::clone(&tells);
        run(Config::default(), || {
            let told = signal("Tide");
            spawn(async move {
                settled().await;
                told.set("Low tide");
                tells.set(true);
            });
            text(move || told.get()).height(40.0)
        })
    };
    let lived = tape_live_until([300.0, 400.0], move || is_told.get(), app.clone());
    let replay = played(&lived.tape, app);
    assert_eq!(replay.read(), ["Low tide"]);
    assert_eq!(replay.difference(), None);
}

#[test]
fn a_thread_that_worked_for_another_session_does_not_go_on_in_its_language() {
    for _ in 0..20 {
        for tag in ["de", "pt-BR"] {
            assert_eq!(language_of_work_in_a_session_of(tag), tag);
        }
    }
}

#[test]
fn the_work_of_a_test_has_its_folder() {
    let mut app = Headless::new(300.0, 400.0, 1.0, || {
        let told = signal(String::new());
        let folders = || format!("{:?} {:?}", folder_of_test(), Headless::directory());
        spawn(async move { told.set(background(folders).await) });
        text(move || told.get())
    });
    app.settle();
    let own = Headless::directory();
    assert_eq!(app.read(), [format!("{:?} {own:?}", Some(&own))]);
}
