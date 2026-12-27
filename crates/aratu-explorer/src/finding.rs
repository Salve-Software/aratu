//! What is wrong with an app, in words.

use std::fmt;
use std::panic::Location;

use aratu_ui::Rect;

use crate::snippet;

/// What a finding is about, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    Panic,
    NeverRests,
    LoadsForever,
    /// What Aratu itself tells in development, such as a signal that is read only once.
    Warning,
    NoServer,
    SilentServer,
    ToldTooEarly,
    NothingToSee,
    OutOfReach,
    UnreadableText,
    CutText,
    Overflow,
    Overlap,
    UnderBars,
    NotRestored,
    DeadButton,
    UnnamedControl,
    SmallControl,
    UndescribedImage,
    NoMargin,
    /// What goes on for a user who asked for less motion, and Aratu cannot tell what it is.
    NeverStill,
}

/// A place in the code of the app.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// Something that is wrong with a screen: what, where, and what to do about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub rule: Rule,
    pub problem: String,
    pub help: String,
    /// In the window, for a picture that shows it.
    pub frame: Rect,
    pub place: Option<Place>,
}

impl From<&Location<'_>> for Place {
    fn from(location: &Location<'_>) -> Self {
        Self {
            file: location.file().to_owned(),
            line: location.line(),
            column: location.column(),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}:{}", self.file, self.line, self.column)
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            rule,
            problem,
            help,
            place,
            ..
        } = self;
        writeln!(out, "{problem} [{rule:?}]")?;
        if let Some(place) = place {
            writeln!(out, "  --> {place}")?;
            if let Some(code) = snippet::shown(place) {
                writeln!(out, "{code}")?;
            }
        }
        writeln!(out, "  = help: {help}")
    }
}
