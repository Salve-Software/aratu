//! The frameworks of others that an app for iPhones has in it.

use std::cell::{Cell, RefCell};
use std::future::{Future, poll_fn};
use std::io::{Error, Result};
use std::pin::pin;
use std::rc::Rc;
use std::task::{Poll, Waker};

use aratu_ui::{Headless, ReplySender, ask_outside, settled};

thread_local! {
    // Whose load is not over, in the order in which they came.
    static LINE: RefCell<Vec<Rc<Place>>> = RefCell::default();
}

#[derive(Default)]
struct Place {
    name: String,
    is_hurried: Cell<bool>,
    is_left: Cell<bool>,
    watchers: RefCell<Vec<Waker>>,
}

struct HeldPlace(Rc<Place>);

impl Place {
    fn mark(&self, what: &Cell<bool>) {
        what.set(true);
        self.watchers.take().into_iter().for_each(Waker::wake);
    }

    async fn marked(&self, what: &Cell<bool>) {
        poll_fn(|cx| {
            if what.get() {
                return Poll::Ready(());
            }
            let mut watchers = self.watchers.borrow_mut();
            if !watchers.iter().any(|known| known.will_wake(cx.waker())) {
                watchers.push(cx.waker().clone());
            }
            Poll::Pending
        })
        .await;
    }
}

impl HeldPlace {
    fn at_the_end(name: &str) -> Self {
        let place = Rc::new(Place {
            name: name.into(),
            ..Place::default()
        });
        LINE.with_borrow_mut(|line| line.push(Rc::clone(&place)));
        Self(place)
    }
}

impl Drop for HeldPlace {
    fn drop(&mut self) {
        LINE.with_borrow_mut(|line| line.retain(|place| !Rc::ptr_eq(place, &self.0)));
        self.0.mark(&self.0.is_left);
    }
}

/// Loads one of the `frameworks` of `[package.metadata.aratu.ios]`, beside the app and once that is `settled`,
/// so that it opens as if it had none. In a test and on other systems there is none to load.
pub async fn load_framework(name: &str) -> Result<()> {
    let own = HeldPlace::at_the_end(name);
    let mut hurried = pin!(own.0.marked(&own.0.is_hurried));
    let mut rest = pin!(settled());
    poll_fn(|cx| match hurried.as_mut().poll(cx) {
        Poll::Ready(()) => Poll::Ready(()),
        Poll::Pending => rest.as_mut().poll(cx),
    })
    .await;
    load_beside(name).await
}

/// Loads a framework at once, for what the user asks for before the app is at rest, such as a chat. Who waits
/// for it with `load_framework` has it too, and goes on first. It may take a second: show that it is coming.
pub async fn load_framework_now(name: &str) -> Result<()> {
    let mut before = LINE.with_borrow(Clone::clone);
    before.retain(|place| place.name == name);
    let _own = HeldPlace::at_the_end(name);
    for place in before {
        place.mark(&place.is_hurried);
        place.marked(&place.is_left).await;
    }
    load_beside(name).await
}

async fn load_beside(name: &str) -> Result<()> {
    let loaded = ask_outside("load a framework", |sender| {
        if Headless::is_running() {
            sender.send(Err(format!("a test has no framework {name}")));
        } else {
            load(name, sender);
        }
    });
    let loaded = loaded.await.unwrap_or(Ok(()));
    loaded.map_err(Error::other)
}

#[cfg(target_os = "ios")]
fn load(name: &str, sender: ReplySender<std::result::Result<(), String>>) {
    let name = name.to_owned();
    std::thread::spawn(move || sender.send(crate::apple::load_framework(&name)));
}

#[cfg(not(target_os = "ios"))]
fn load(name: &str, sender: ReplySender<std::result::Result<(), String>>) {
    let system = std::env::consts::OS;
    sender.send(Err(format!("an app for {system} has no framework {name}")));
}

#[cfg(test)]
mod tests {
    use aratu_ui::{column, show, signal, spawn, text};

    use super::*;

    #[test]
    fn who_cannot_wait_has_it_at_once_and_after_those_who_could() {
        let order = signal(Vec::new());
        let note = move |what: &'static str| order.update(|all| all.push(what));
        let at_rest = move |name: &'static str| {
            spawn(async move {
                let _ = load_framework(name).await;
                note(name);
            })
        };
        let mut app = Headless::new(300.0, 100.0, 1.0, move || {
            let _ = [at_rest("Chat"), at_rest("Numbers")];
            text("Chat with us").on_tap(move || {
                for who in ["one opens it", "another does"] {
                    spawn(async move {
                        let _ = load_framework_now("Chat").await;
                        note(who);
                    });
                }
            })
        });
        app.advance(0.1);
        assert_eq!(order.with(Vec::len), 0);
        app.tap("Chat with us");
        app.advance(0.1);
        let mut told = vec!["Chat", "one opens it", "another does"];
        assert_eq!(order.get_untracked(), told);
        app.settle();
        told.push("Numbers");
        assert_eq!(order.get_untracked(), told);
        app.tap("Chat with us");
        app.advance(0.1);
        assert_eq!(order.with(Vec::len), 6);
    }

    #[test]
    fn nobody_waits_for_a_screen_that_closed() {
        let (is_open, is_there) = (signal(true), signal(false));
        let mut app = Headless::new(300.0, 100.0, 1.0, move || {
            let screen = move || {
                spawn(async { drop(load_framework("Chat").await) });
                text("The first screen")
            };
            column().child(show(is_open, screen))
        });
        app.advance(0.1);
        is_open.set(false);
        app.advance(0.1);
        spawn(async move {
            let _ = load_framework_now("Chat").await;
            is_there.set(true);
        });
        app.advance(0.1);
        assert!(is_there.get_untracked());
    }

    #[test]
    fn a_test_goes_on_without_the_frameworks_of_others() {
        let told = signal(String::new());
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move {
                let error = load_framework("Chat").await.expect_err("nothing to load");
                told.set(error.to_string());
            });
            text("Hello")
        });
        app.settle();
        assert_eq!(told.get_untracked(), "a test has no framework Chat");
    }
}
