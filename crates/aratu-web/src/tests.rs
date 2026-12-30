//! A session of an app with a page. A thread stands for the web view here, and tells what one would.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use aratu_ui::{Config, Element, Lived, Replay, column, signal, tape_live_until, text};

use crate::Page;
use crate::address::Place;
use crate::event::{PageEvent, PageState};

const NOBODYS_BUSINESS: &str = "7f3a-of-ana";
const PAUSE: Duration = Duration::from_millis(20);

fn events() -> [PageEvent; 5] {
    let state = PageState {
        url: format!("https://login.example/in?session={NOBODYS_BUSINESS}"),
        title: "Sign in".into(),
        progress: 1.0,
        ..PageState::default()
    };
    [
        PageEvent::Changed(state),
        PageEvent::Arrived {
            http_error: Some(500),
        },
        PageEvent::Finished,
        PageEvent::Said {
            listener: 0,
            text: format!(r#"{{"user":"Ana","token":"{NOBODYS_BUSINESS}"}}"#),
        },
        PageEvent::Caught {
            rule: 0,
            address: format!("my-app://signed-in?code={NOBODYS_BUSINESS}"),
        },
    ]
}

#[derive(Default)]
struct View {
    is_a_thread: Cell<bool>,
    has_told_all: Cell<bool>,
}

fn screen(view: &Rc<View>) -> Element {
    let page = Page::private();
    let (said, code) = (signal(0), signal(0));
    let site = Place::read_site("https://login.example").expect("a site");
    let count = move |text: &str| said.set(text.len());
    page.controller()
        .borrow_mut()
        .add_listener("app", vec![site], Rc::new(RefCell::new(count)));
    let told = Rc::clone(view);
    page.stop_at(["my-app://signed-in"], move |address| {
        code.set(address.len());
        told.has_told_all.set(true);
    });
    if let Some(sender) = page.hear() {
        view.is_a_thread.set(true);
        thread::spawn(move || {
            for event in events() {
                thread::sleep(PAUSE);
                sender.send(event);
            }
        });
    }
    let error = move || page.http_error().unwrap_or_default();
    column()
        .child(text(move || page.title()))
        .child(text(move || format!("{} {}", page.has_loaded(), error())))
        .child(text(move || {
            format!("{} {}", said.get() > 0, code.get() > 0)
        }))
}

#[test]
fn a_session_has_what_a_page_told_and_not_what_lets_somebody_in() {
    let view = Rc::new(View::default());
    let shown = Rc::clone(&view);
    let app = move || {
        let shown = Rc::clone(&shown);
        aratu_ui::run(Config::default(), move || screen(&shown))
    };
    let has_all = || view.has_told_all.get();
    let Lived { tape, read, .. } = tape_live_until([300.0, 200.0], has_all, app.clone());
    let read: Vec<&str> = read.iter().map(|text| text.trim()).collect();
    assert_eq!(read, ["Sign in", "true 500", "true true"]);
    let has = |text: &str| tape.windows(text.len()).any(|part| part == text.as_bytes());
    assert!(has("my-app://signed-in?code=private") && !has(NOBODYS_BUSINESS));

    assert!(view.is_a_thread.replace(false));
    let mut replay = Replay::of(&tape, app).expect("a tape");
    replay.play();
    assert_eq!(replay.difference(), None);
    let labels: Vec<String> = replay.elements().into_iter().map(|it| it.label).collect();
    assert_eq!(labels, read);
    let has_view = view.is_a_thread.get();
    assert!(!has_view, "an app that is played has no web view");
}
