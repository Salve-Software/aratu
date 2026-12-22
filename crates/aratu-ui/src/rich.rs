//! Texts of parts that are each set in their own way: words in bold, in a color, that are tapped.

use aratu_scene::Rgba;
use aratu_text::{FontFamily, Icon, Weight};

use crate::Element;
use crate::element::props::{Fixed, IntoProp, Prop, PropBox};
use crate::element::texts::{Content, written};
use crate::host::gestures::listeners::Tap;

/// What an icon is in the text it is in: a character that stands for an object.
pub(crate) const OBJECT: &str = "\u{fffc}";

/// A part of a `rich` text. What it is not told is as in the text around it.
pub struct Span {
    pub(crate) words: String,
    pub(crate) look: aratu_text::Span,
    pub(crate) tap: Option<Tap>,
}

/// A part of a `rich` text that shows some words.
pub fn span(words: impl Into<String>) -> Span {
    Span {
        words: words.into(),
        look: aratu_text::Span::default(),
        tap: None,
    }
}

impl From<&str> for Span {
    fn from(words: &str) -> Self {
        span(words)
    }
}

impl From<String> for Span {
    fn from(words: String) -> Self {
        span(words)
    }
}

impl From<Icon> for Span {
    /// An icon among the words, as large as they are.
    fn from(icon: Icon) -> Self {
        let mut shown = span(OBJECT);
        shown.look.icon = Some(icon);
        shown
    }
}

impl Span {
    pub fn bold(self) -> Self {
        self.weight(Weight::BOLD)
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.look.weight = Some(weight);
        self
    }

    pub fn italic(mut self) -> Self {
        self.look.italic = Some(true);
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.look.color = Some(color);
        self
    }

    pub fn font(mut self, family: &'static FontFamily) -> Self {
        self.look.family = Some(family);
        self
    }

    /// Draws a line under the words.
    pub fn underline(mut self) -> Self {
        self.look.underline = true;
        self
    }

    /// Draws a line through the words.
    pub fn strike(mut self) -> Self {
        self.look.strike = true;
        self
    }

    /// Makes the words a link: `tap` runs when they are tapped, and nothing under them hears it.
    pub fn on_tap(mut self, tap: impl FnMut() + 'static) -> Self {
        self.tap = Some(Box::new(tap));
        self
    }
}

impl<const N: usize> IntoProp<Vec<Span>, Fixed> for [Span; N] {
    fn into_prop(self) -> PropBox<Vec<Span>> {
        PropBox(Prop::Fixed(self.into()))
    }
}

/// Shows parts one after the other as a text, each set in its own way.
pub fn rich<Kind>(spans: impl IntoProp<Vec<Span>, Kind>) -> Element {
    written(Content::Spans(Box::new(spans.into_prop().0)), 16.0)
}
