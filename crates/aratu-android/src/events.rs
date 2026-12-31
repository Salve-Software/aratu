//! What the activity tells the app.

use std::time::{Duration, Instant};

use crate::input::InputEvent;
use crate::native_views::ReturnedTouch;

/// The content of a text field, with its ranges in UTF-16 units. What an input method wrote has the number
/// of what the app had given it last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorState {
    pub number: i32,
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// A field that an autofill service may fill in: its number, its `android.text.InputType`, its hints with
/// a space between them, its text, and its left, top, right and bottom in pixels of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FillableField {
    pub number: u32,
    pub input_type: i32,
    pub hints: &'static str,
    pub text: String,
    pub is_enabled: bool,
    pub sides: [i32; 4],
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

/// What happens to the activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityEvent {
    Started,
    Resumed,
    Paused,
    Stopped,
    /// The system waits for the state of the app, to give it back some day.
    StateNeeded,
    Destroyed,
}

/// What happens to the window of the activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEvent {
    Came,
    Resized,
    /// The system waits for a frame. It goes on with `Bridge::window_drawn`.
    RedrawNeeded,
    Went,
}

/// What the back gesture of the system does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackEvent {
    Started {
        edge: i32,
        y: f32,
    },
    Progressed {
        progress: f32,
        y: f32,
    },
    Cancelled,
    Invoked,
    /// It is about to close the keyboard. It progresses as the other one does.
    KeyboardStarted,
    KeyboardEnded,
}

/// An event of the activity.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Activity(ActivityEvent),
    Window(WindowEvent),
    ConfigurationChanged,
    Input(InputEvent),
    InsetsChanged([i32; 4], i32),
    KeyboardMoving(KeyboardMotion),
    TextEdited(EditorState),
    FieldFilled {
        number: u32,
        text: String,
    },
    TextSubmitted,
    FocusLost,
    MenuClosed,
    Back(BackEvent),
    MemoryLow,
    LinkOpened(String),
    AccessibilityChanged {
        enabled: bool,
    },
    AccessibilityAction {
        id: i32,
        action: AccessAction,
    },
    FocusRingChanged {
        id: i32,
        color: i32,
        width: i32,
    },
    NativeViewDrawn {
        serial: i64,
    },
    /// Somebody writes in the view with this number. The sides are those of the field in it, in pixels.
    NativeFieldShown {
        view: u32,
        sides: [i32; 4],
    },
    TouchReturned(ReturnedTouch),
}

impl Event {
    pub(crate) fn replaces(&self, earlier: &Self) -> bool {
        match (self, earlier) {
            (Self::TextEdited(state), Self::TextEdited(earlier)) => state.number == earlier.number,
            (Self::InsetsChanged(..), Self::InsetsChanged(..))
            | (Self::ConfigurationChanged, Self::ConfigurationChanged)
            | (Self::Window(WindowEvent::Resized), Self::Window(WindowEvent::Resized)) => true,
            _ => false,
        }
    }
}
