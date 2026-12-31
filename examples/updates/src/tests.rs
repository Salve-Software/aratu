use aratu::{Headless, updates};

use super::{SAID, TAKES_THE_NEXT, app};

fn open() -> Headless {
    Headless::new(390.0, 844.0, 2.0, app)
}

#[test]
fn it_says_with_which_update_it_runs() {
    let app = open();
    assert!(
        app.find("This is the app as the store gave it out.")
            .is_some()
    );
    updates::run_with(Some(3));
    let app = Headless::new(390.0, 844.0, 2.0, || {
        updates::run_with(Some(3));
        super::app()
    });
    assert!(app.find("This is update 3.").is_some());
}

#[test]
fn one_that_arrives_is_there_from_the_next_start_or_at_once() {
    let mut app = open();
    assert!(app.find("Nothing newer is there.").is_some());
    updates::arrive(4);
    app.settle();
    if SAID != TAKES_THE_NEXT {
        let told = "Update 4 is there from the next start on, or now.";
        assert!(app.find(told).is_some());
        app.tap("Take it now");
        app.settle();
    }
    assert!(app.find("Nothing newer is there.").is_some());
    assert_eq!(updates::running(), Some(4));
}

#[test]
fn an_app_that_cargo_runs_says_that_it_gets_none() {
    let mut app = open();
    app.tap("Look now");
    app.settle();
    let told = "only an app of `aratu build` gets updates.";
    assert!(app.find(told).is_some());
}
