//! The events of the Java side, queued until the shell takes them.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::input::InputEvent;
use crate::native_views::ReturnedTouch;

/// The content of a text field, with its ranges in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorState {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// A keyboard animation, in pixels. The app drives it when it has no `start`, and the keyboard is
/// held where it is when it has no `to`.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardMotion {
    pub from: i32,
    pub to: Option<i32>,
    pub min_inset: i32,
    pub start: Option<Instant>,
    pub duration: Duration,
    pub refresh_period: Duration,
    pub curve: Vec<f32>,
}

/// An action that an accessibility service performs on an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessAction {
    Activate,
    ScrollBackward,
    ScrollForward,
    Reveal,
    SetText(String),
    Increment,
    Decrement,
    Named(usize),
}

/// An event of the activity.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Input(InputEvent),
    InsetsChanged([i32; 4], i32),
    KeyboardMoving(KeyboardMotion),
    TextEdited(EditorState),
    TextSubmitted,
    FocusLost,
    MenuClosed,
    BackStarted { edge: i32, y: f32 },
    KeyboardBackStarted,
    KeyboardBackEnded,
    BackProgressed { progress: f32, y: f32 },
    BackCancelled,
    BackInvoked,
    MemoryLow,
    LinkOpened(String),
    AccessibilityChanged { enabled: bool },
    AccessibilityAction { id: i32, action: AccessAction },
    FocusRingChanged { id: i32, color: i32, width: i32 },
    NativeViewDrawn { serial: i64 },
    TouchReturned(ReturnedTouch),
}

impl Event {
    fn replaces(&self, earlier: &Self) -> bool {
        matches!(
            (self, earlier),
            (Self::InsetsChanged(..), Self::InsetsChanged(..))
                | (Self::TextEdited(_), Self::TextEdited(_))
        )
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;
type PresentFrame = Arc<dyn Fn(Option<Instant>) + Send + Sync>;

struct Queue {
    listener: u64,
    events: Vec<Event>,
    wake: Option<Wake>,
    present_frame: Option<PresentFrame>,
}

// The native methods of a class get no context, so the process has one queue.
static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    listener: 0,
    events: Vec::new(),
    wake: None,
    present_frame: None,
});

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

// An activity that comes while the last one goes is the only one that takes the events.
pub(crate) struct Listener(u64);

impl Listener {
    pub(crate) fn new(
        wake: impl Fn() + Send + Sync + 'static,
        present_frame: impl Fn(Option<Instant>) + Send + Sync + 'static,
    ) -> Self {
        let mut queue = queue();
        let listener = queue.listener + 1;
        *queue = Queue {
            listener,
            events: Vec::new(),
            wake: Some(Arc::new(wake)),
            present_frame: Some(Arc::new(present_frame)),
        };
        Self(listener)
    }

    pub(crate) fn take(&self) -> Vec<Event> {
        let mut queue = queue();
        if queue.listener == self.0 {
            std::mem::take(&mut queue.events)
        } else {
            Vec::new()
        }
    }
}

pub(crate) fn push(event: Event) {
    let wake = {
        let mut queue = queue();
        queue.events.pop_if(|earlier| event.replaces(earlier));
        queue.events.push(event);
        queue.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

pub(crate) fn present_keyboard_frame(vsync: Option<Instant>) {
    let present_frame = queue().present_frame.clone();
    if let Some(present_frame) = present_frame {
        present_frame(vsync);
    }
}
