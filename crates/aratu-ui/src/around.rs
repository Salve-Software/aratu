//! The app in Swift, Kotlin or another language that shows this one as a screen of its own, if one does.
//! What the two tell each other is JSON on the way.

use std::any::type_name;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use aratu_reactive::{Signal, reading, signal_per_app, unowned};
use aratu_shell::around;
use serde::Serialize;
use serde::de::DeserializeOwned;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::headless::device::on_test_phone;
use crate::tape::fact_of_now;
use crate::{Headless, listen_outside};

thread_local! {
    static GIVEN: Signal<Option<Rc<str>>> = signal_per_app(|| None);
    // It is gone with the app that listens, and the next one on the thread listens anew.
    static LISTENER: RefCell<Weak<fn()>> = const { RefCell::new(Weak::new()) };
}

#[cfg(feature = "hosted")]
thread_local! {
    static CAN_LEAVE: Signal<bool> = signal_per_app(|| false);
}

#[derive(Default)]
struct Answers(Vec<String>);

/// Returns what the app around gives this one as it shows it, such as the `id` of what to open, or
/// `None` if there is no app around or it gives nothing. Reactive, as it may give something else later.
#[cfg_attr(debug_assertions, track_caller)]
pub fn given<T: DeserializeOwned>() -> Option<T> {
    follow();
    let json = reading(|| GIVEN.with(|given| given.get()))?;
    let error = match serde_json::from_str(&json) {
        Ok(value) => return value,
        Err(error) => error,
    };
    let kind = type_name::<T>();
    let told = format!("the app around gives {json}, which is no `{kind}`: {error}");
    assert!(!Headless::is_running(), "{told}");
    eprintln!("aratu: {told}");
    None
}

/// Tells the app around something, such as what was chosen. `onAnswer` hears it in Swift, and
/// `setOnAnswer` in Java and Kotlin, which may close the screen then.
pub fn answer(value: impl Serialize) {
    let json = match serde_json::to_string(&value) {
        Ok(json) => json,
        Err(error) => return eprintln!("aratu: an answer cannot be written as JSON: {error}"),
    };
    if Headless::is_running() {
        on_test_phone(|Answers(answers)| answers.push(json));
    } else if !around::answer(&json) {
        eprintln!("aratu: no app is around this one to hear the answer {json}");
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn can_leave() -> bool {
    follow();
    CAN_LEAVE.with(|can_leave| can_leave.get())
}

#[cfg(feature = "hosted")]
pub(crate) fn leave() {
    around::leave();
}

fn follow() {
    if Headless::is_asked() || LISTENER.with_borrow(Weak::strong_count) > 0 {
        return;
    }
    let listener: Rc<fn()> = Rc::new(look_again);
    LISTENER.set(Rc::downgrade(&listener));
    let teller = unowned(|| listen_outside("the app around", move |()| listener()));
    if let Some(teller) = teller {
        around::follow(move || teller.send(()));
    }
    look_again();
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&LISTENER, Weak::new());
}

fn look_again() {
    give(fact_of_now("given by the app around", around::given));
    #[cfg(feature = "hosted")]
    {
        let now = fact_of_now("the app around is under this one", around::can_leave);
        CAN_LEAVE.with(|can_leave| can_leave.set(now));
    }
}

fn give(json: Option<String>) {
    GIVEN.with(|given| given.set(json.map(Rc::from)));
}

impl Headless {
    /// Gives the app what an app around it would, as it opens or while it runs: a value that `given`
    /// reads. `Headless::launch(|| { Headless::give(7); run() })` opens it with one.
    pub fn give(value: impl Serialize) {
        let json = serde_json::to_string(&value);
        give(Some(json.expect("a value that can be written as JSON")));
    }

    /// Returns what the app told the app around it with `answer`, since it was opened.
    #[track_caller]
    pub fn answers<T: DeserializeOwned>() -> Vec<T> {
        let read = |json: &String| {
            let answer = serde_json::from_str(json);
            let kind = type_name::<T>();
            answer.unwrap_or_else(|error| panic!("the answer {json} is no `{kind}`: {error}"))
        };
        on_test_phone(|Answers(answers)| answers.iter().map(read).collect())
    }

    pub(crate) fn give_nothing() {
        give(None);
    }
}
