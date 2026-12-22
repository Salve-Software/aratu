//! What the activity heard and the shell has yet to take.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What a text field holds: its text, and its selection and composition in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// Something the activity heard, `Reading` when a service begins to read the screen or none does.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Edges([i32; 4]),
    Slides(Way),
    Edited(Edit),
    Submitted,
    Back,
    BackStarted,
    BackMoved(f32),
    BackCancelled,
    MenuClosed,
    Reading(bool),
    ShortOfMemory,
    Asked(i32, i32, String),
    Marked(i32, i32, i32),
    Opened(String),
    NativeViewDrawn(i64),
}

/// The way of the keyboard, in pixels it covers: to nowhere if it halts, and led if it did not begin.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub from: i32,
    pub to: Option<i32>,
    pub least: i32,
    pub began: Option<Instant>,
    pub lasts: Duration,
    pub refresh: Duration,
    pub curve: Vec<f32>,
}

type Wake = Arc<dyn Fn() + Send + Sync>;
type Show = Arc<dyn Fn(Option<Instant>) + Send + Sync>;

/// One for the process, as the natives of a class are functions that know of nothing else.
struct Inbox {
    events: Vec<Event>,
    wake: Option<Wake>,
    show: Option<Show>,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    events: Vec::new(),
    wake: None,
    show: None,
});

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts over with an activity: `wake` is called for events, and `show` for a keyboard's frames.
pub(crate) fn listen(
    wake: impl Fn() + Send + Sync + 'static,
    show: impl Fn(Option<Instant>) + Send + Sync + 'static,
) {
    *inbox() = Inbox {
        events: Vec::new(),
        wake: Some(Arc::new(wake)),
        show: Some(Arc::new(show)),
    };
}

/// Keeps an event for the shell and wakes it; an edge or an edit replaces the one before.
pub(crate) fn hear(event: Event) {
    let wake = {
        let mut inbox = inbox();
        let replaces = matches!(
            (&event, inbox.events.last()),
            (Event::Edges(_), Some(Event::Edges(_))) | (Event::Edited(_), Some(Event::Edited(_)))
        );
        if replaces {
            inbox.events.pop();
        }
        inbox.events.push(event);
        inbox.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

/// Has the frame shown that goes with where the keyboard is, at a refresh if one is known.
pub(crate) fn show_frame(refresh: Option<Instant>) {
    let show = inbox().show.clone();
    if let Some(show) = show {
        show(refresh);
    }
}

pub(crate) fn take() -> Vec<Event> {
    std::mem::take(&mut inbox().events)
}
