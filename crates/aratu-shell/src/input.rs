//! What the user does: pointers, keys and text.

use std::ops::Range;
use std::time::Instant;

use crate::AppState;

/// The mouse, or a finger, identified by a number until it is lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touch(u32),
}

/// A point that a pointer went through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracePoint {
    pub at: [f32; 2],
    pub time: Instant,
}

/// A key press other than typed text. `Character` is for shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Tab,
    Character(char),
}

/// The modifier keys held. `command` is Command on Apple systems and Ctrl elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
}

/// The side of the screen from which the system's back gesture came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackEdge {
    Left,
    Right,
}

/// The system's back gesture before it ends: its progress, from 0 to 1, and how far down the finger
/// went, in points. One that a button began has no edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackPreview {
    Began(Option<BackEdge>),
    Moved { progress: f32, by: f32 },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Down {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Move {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Up {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Cancel,
    /// A tap on the status bar of an iPhone.
    StatusBar,
    Back,
    BackPreview(BackPreview),
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    Pinch {
        x: f32,
        y: f32,
        scale: f32,
        turn: f32,
    },
    PinchEnd,
    AppState(AppState),
    LowMemory,
    Resize,
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    Text(String),
    Compose(String),
    Edit(EditState),
    /// The phone filled in a field, which need not have the focus.
    Fill {
        field: u32,
        text: String,
    },
    /// The phone went on to another field by itself, as after it filled in some.
    FocusField(u32),
    /// A native view took the keyboard from the focused field.
    FocusLost,
    /// Somebody writes in a native view: its number, and where in it. Of a page of the web that is all of it,
    /// as only the page knows its fields.
    NativeField {
        view: u32,
        frame: [f32; 4],
    },
    MenuClosed,
    Woken,
}

/// The text of a field, with its selection and composition in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub text: String,
    pub anchor: usize,
    pub cursor: usize,
    pub composing: Option<Range<usize>>,
}

/// The kind of text a field takes, which sets its soft keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keyboard {
    #[default]
    Text,
    Number,
    Decimal,
    SignedNumber,
    Phone,
    Email,
    Url,
}

impl Keyboard {
    /// Whether an iPhone shows only digits for it, with no return key.
    #[doc(hidden)]
    pub fn is_pad(self) -> bool {
        matches!(self, Self::Number | Self::Decimal | Self::Phone)
    }
}

/// What a field is for, by which a phone offers what it knows of its user: a password that it keeps, the
/// code of a message, their name or their address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Autofill {
    #[default]
    Off,
    Username,
    Password,
    NewPassword,
    OneTimeCode,
    Email,
    Phone,
    Name,
    GivenName,
    FamilyName,
    StreetAddress,
    City,
    Region,
    PostalCode,
    Country,
}

impl Autofill {
    #[doc(hidden)]
    pub fn is_password(self) -> bool {
        matches!(self, Self::Password | Self::NewPassword)
    }
}

/// The letters that a soft keyboard starts in capitals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capitalize {
    #[default]
    Never,
    Words,
    Sentences,
    Characters,
}

/// What the return key of a soft keyboard says that it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReturnKey {
    #[default]
    Return,
    Next,
    Done,
    Go,
    Search,
    Send,
}

/// A field whose text has styles, which the platform does not know: the field copies and pastes them, and
/// takes steps back, by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyledInput {
    pub can_undo: bool,
    pub can_redo: bool,
}

/// A field of the screen that a phone may fill in, with its number, which stays the same.
#[derive(Clone, Debug, PartialEq)]
pub struct FillableField {
    pub number: u32,
    pub autofill: Autofill,
    pub keyboard: Keyboard,
    pub frame: [f32; 4],
    pub text: String,
    pub is_multiline: bool,
    pub is_enabled: bool,
}

/// What happens to the fields that a phone may fill in, once one of them had the focus.
#[derive(Clone, Debug, PartialEq)]
pub enum FormEvent {
    /// These are on the screen, in the order in which they are read.
    Shown(Vec<FillableField>),
    /// The one that is written in is somewhere else, as after its page was scrolled.
    Moved { number: u32, frame: [f32; 4] },
    /// Those with these numbers left, a field for a password among them, which the phone offers to save.
    Done(Vec<u32>),
}

/// The focused text field, as given to the platform's text input. One that a phone may fill in has a
/// number, and one whose keyboard has no return key the word of a button over it, which does the same.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInput {
    pub node: usize,
    pub number: Option<u32>,
    pub autofill: Autofill,
    pub caret: [f32; 4],
    pub frame: [f32; 4],
    pub size: f32,
    pub state: EditState,
    pub keyboard: Keyboard,
    pub button: Option<&'static str>,
    pub capitalize: Capitalize,
    pub return_key: ReturnKey,
    pub autocorrect: bool,
    pub secure: bool,
    pub multiline: bool,
    pub read_only: bool,
    pub styled: Option<StyledInput>,
    pub menu: Option<[f32; 4]>,
    pub loupe: Option<[f32; 4]>,
}
