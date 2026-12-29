use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{Config, Error, sleep, text};

use super::*;

type Seen = Rc<RefCell<Vec<String>>>;

fn run(seen: &Seen) -> impl Fn() -> Result<(), Error> + 'static + use<> {
    let seen = Rc::clone(seen);
    move || {
        let told = Rc::clone(&seen);
        on_refresh(move |wake| {
            let told = Rc::clone(&told);
            async move {
                sleep(Duration::from_secs(2)).await;
                let chat = wake.data.get("chat").cloned();
                told.borrow_mut()
                    .push(chat.unwrap_or("now and then".into()));
            }
        });
        let seen = Rc::clone(&seen);
        aratu_ui::run(Config::default(), move || {
            seen.borrow_mut().push("opened".into());
            text("Chats")
        })
    }
}

#[test]
fn a_closed_app_works_without_opening() {
    let seen = Seen::default();
    let run = run(&seen);
    let mut app = Headless::launch(&run);
    wake(&mut app, &run, [("chat", "7")]);
    wake(&mut app, &run, []);
    assert_eq!(*seen.borrow(), ["opened", "7", "now and then"]);
    app.relaunch(&run);
    assert_eq!(app.read(), ["Chats"]);
    assert_eq!(seen.borrow().last().map(String::as_str), Some("opened"));
}

#[test]
fn a_test_knows_how_often_the_app_wants_to_be_woken() {
    let _app = Headless::new(100.0, 100.0, 1.0, || text("Chats"));
    assert_eq!(refreshes_every(), None);
    refresh_every(Duration::from_hours(6));
    assert_eq!(refreshes_every(), Some(Duration::from_hours(6)));
    stop_refreshing();
    assert_eq!(refreshes_every(), None);
}
