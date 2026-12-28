//! What an app does on other threads, in a session and in a test.

use std::env;

use super::*;
use crate::system::{System, system};
use crate::{Config, Headless, background, folder_of_test, spawn};

#[test]
fn work_is_done_on_the_system_of_the_session() {
    let app = || {
        run(Config::default(), || {
            let told = signal(String::new());
            spawn(async move { told.set(format!("{:?}", background(system).await)) });
            text(move || told.get())
        })
    };
    let tape = used(app, [], 100);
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
