use std::cell::RefCell;
use std::future::{Future, Ready, ready};
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use crate::{
    Config, Error, Headless, KeptAsk, column, resumable, run, saved, show, signal, sleep, spawn,
    step, text,
};

type Log = Rc<RefCell<Vec<String>>>;

fn letters(log: &Log) -> Result<(), Error> {
    let log = Rc::clone(log);
    run(Config::default(), move || {
        let sent = saved("sent", 0);
        let send = resumable("send", move || {
            let log = Rc::clone(&log);
            async move {
                log.borrow_mut().push(format!("begun after {}", sent.get()));
                sleep(Duration::from_secs(5)).await;
                sent.update(|sent| *sent += 1);
            }
        });
        let state = move || if send.is_running() { "Sending" } else { "Send" };
        let count = text(move || format!("{} sent", sent.get()));
        let button = text(state).padding(60.0).on_tap(move || send.start());
        column().child(button).child(count)
    })
}

#[test]
fn a_task_that_the_system_ended_begins_again() {
    let log = Log::default();
    let run = || letters(&log);
    let mut app = Headless::launch(run);
    app.tap("Send");
    app.advance(2.0);
    assert_eq!(app.read(), ["Sending", "0 sent"]);
    app.restart(run);
    assert_eq!(app.read(), ["Sending", "0 sent"]);
    app.advance(6.0);
    assert_eq!(app.read(), ["Send", "1 sent"]);
    app.restart(run);
    app.advance(6.0);
    assert_eq!(app.read(), ["Send", "1 sent"], "it is done");
    assert_eq!(*log.borrow(), ["begun after 0"; 2]);
}

#[test]
fn it_does_not_begin_again_in_an_app_that_its_user_closed() {
    let log = Log::default();
    let run = || letters(&log);
    let mut app = Headless::launch(run);
    app.tap("Send");
    app.advance(2.0);
    app.relaunch(run);
    assert_eq!(app.read(), ["Send", "0 sent"]);
}

#[test]
fn a_second_start_waits_for_no_one() {
    let log = Log::default();
    let mut app = Headless::launch(|| letters(&log));
    app.tap("Send");
    app.advance(2.0);
    app.tap("Sending");
    app.advance(20.0);
    assert_eq!(app.read(), ["Send", "1 sent"]);
}

#[test]
fn it_ends_with_the_screen_that_it_is_of() {
    let (is_open, done) = (signal(true), signal(0));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        column().child(show(is_open, move || {
            let wait = resumable("wait", move || async move {
                sleep(Duration::from_secs(1)).await;
                done.update(|done| *done += 1);
            });
            text("Wait").on_tap(move || wait.start())
        }))
    });
    app.tap("Wait");
    is_open.set(false);
    app.advance(3.0);
    assert_eq!(done.get(), 0);
}

fn phone_with(task: impl Fn(Log) -> Boxed + 'static, log: &Log) -> impl Fn() -> Result<(), Error> {
    let (task, log) = (Rc::new(task), Rc::clone(log));
    move || {
        let (task, log) = (Rc::clone(&task), Rc::clone(&log));
        run(Config::default(), move || {
            let work = resumable("work", move || task(Rc::clone(&log)));
            text("Work").padding(60.0).on_tap(move || work.start())
        })
    }
}

type Boxed = Pin<Box<dyn Future<Output = ()>>>;

fn note(log: &Log, what: &str) -> Ready<String> {
    log.borrow_mut().push(what.into());
    ready(what.to_uppercase())
}

#[test]
fn a_step_that_is_done_is_not_done_again() {
    let log = Log::default();
    let app = phone_with(
        |log| {
            Box::pin(async move {
                let photo = step(|| note(&log, "photo")).await;
                sleep(Duration::from_secs(1)).await;
                let place = step(|| note(&log, "place")).await;
                sleep(Duration::from_secs(1)).await;
                log.borrow_mut().push(format!("{photo} of {place}"));
            })
        },
        &log,
    );
    let mut phone = Headless::launch(&app);
    phone.tap("Work");
    phone.advance(0.5);
    phone.restart(&app);
    assert_eq!(log.take(), ["photo"]);
    phone.advance(1.5);
    phone.restart(&app);
    phone.advance(3.0);
    assert_eq!(log.take(), ["place", "PHOTO of PLACE"]);

    phone.restart(&app);
    phone.tap("Work");
    phone.advance(3.0);
    let all = ["photo", "place", "PHOTO of PLACE"];
    assert_eq!(log.take(), all, "what was kept went with the task");
}

#[test]
fn a_step_that_was_not_done_is_done_again() {
    let log = Log::default();
    let app = phone_with(
        |log| {
            Box::pin(async move {
                let sent = step(|| async {
                    log.borrow_mut().push("begun".into());
                    sleep(Duration::from_secs(2)).await;
                    7
                });
                let sent = sent.await;
                log.borrow_mut().push(format!("sent {sent}"));
            })
        },
        &log,
    );
    let mut phone = Headless::launch(&app);
    phone.tap("Work");
    phone.advance(1.0);
    phone.restart(&app);
    phone.advance(3.0);
    assert_eq!(log.take(), ["begun", "begun", "sent 7"]);
}

#[test]
fn steps_of_a_step_have_names_of_their_own() {
    let log = Log::default();
    let name = |log: Log| async move {
        let KeptAsk { name, is_again } = KeptAsk::current().expect("a step");
        log.borrow_mut().push(format!("{name}, {is_again}"));
    };
    let app = phone_with(
        move |log| {
            Box::pin(async move {
                step(|| async {
                    step(|| name(Rc::clone(&log))).await;
                    step(|| name(Rc::clone(&log))).await;
                })
                .await;
                sleep(Duration::from_secs(1)).await;
                step(|| name(Rc::clone(&log))).await;
            })
        },
        &log,
    );
    let mut phone = Headless::launch(&app);
    phone.tap("Work");
    phone.advance(0.5);
    phone.restart(&app);
    phone.advance(2.0);
    let names = ["work 0 0, false", "work 0 1, false", "work 1, true"];
    assert_eq!(log.take(), names);
    assert_eq!(KeptAsk::current(), None);
}

#[test]
fn outside_of_such_a_task_a_step_is_only_done() {
    let done = signal(0);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move { done.set(step(|| async { 5 }).await) });
        column()
    });
    app.settle();
    assert_eq!(done.get(), 5);
}
