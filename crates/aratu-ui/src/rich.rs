//! Text with several styles, and links inside it.

use aratu_reactive::Ignorable;
use aratu_scene::Rgba;
use aratu_text::{FontFamily, Icon, Weight};

use crate::Element;
use crate::element::props::{Fixed, IntoProp, Prop, PropBox};
use crate::element::texts::{TextContent, text_element};
use crate::host::gestures::handlers::TapHandler;
use crate::host::text_grounds::{GROUNDS, Grounds};

pub(crate) const OBJECT: &str = "\u{fffc}";

pub(crate) type ShowText = Box<dyn FnMut(usize)>;

// A text of several styles: its spans, or what shows it in the label of a node.
pub(crate) enum Parts {
    Spans(Prop<Vec<Span>>),
    Composed(ShowText),
}

type ReadColor = Box<dyn Fn() -> Rgba>;

// The colors of a span that something tells, as a theme does.
#[derive(Default)]
pub(crate) struct Inks {
    letters: Option<ReadColor>,
    ground: Option<ReadColor>,
}

impl Inks {
    pub(crate) fn read(&self) -> [Option<Rgba>; 2] {
        [&self.letters, &self.ground].map(|ink| ink.as_ref().map(|read| read()))
    }

    fn are_told(&self) -> bool {
        self.letters.is_some() || self.ground.is_some()
    }
}

/// A part of a `rich` text. Without properties of its own, it has the style of the text.
pub struct Span {
    pub(crate) words: String,
    pub(crate) look: aratu_text::Span,
    pub(crate) inks: Inks,
    pub(crate) tap: Option<TapHandler>,
    pub(crate) grounds: Option<&'static Grounds>,
}

/// A `Span` with this text.
pub fn span(words: impl Into<String>) -> Span {
    Span {
        words: words.into(),
        look: aratu_text::Span::default(),
        inks: Inks::default(),
        tap: None,
        grounds: None,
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

    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        (self.look.color, self.inks.letters) = parts_of(color.into_prop().0);
        self
    }

    pub fn font(mut self, family: &'static FontFamily) -> Self {
        self.look.family = Some(family);
        self
    }

    pub fn underline(mut self) -> Self {
        self.look.underline = true;
        self
    }

    /// Paints a color behind the letters, as of a word that is looked for.
    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        (self.look.ground, self.inks.ground) = parts_of(color.into_prop().0);
        self.grounds = Some(GROUNDS);
        self
    }

    /// Draws a line through the text.
    pub fn strike(mut self) -> Self {
        self.look.strike = true;
        self
    }

    /// Makes the span a link.
    pub fn on_tap<R: Ignorable>(mut self, mut tap: impl FnMut() -> R + 'static) -> Self {
        let tap = move || {
            tap();
        };
        self.tap = Some(Box::new(tap));
        self
    }

    pub(crate) fn read_inks(&mut self) {
        let [letters, ground] = self.inks.read();
        self.look.color = letters.or(self.look.color);
        self.look.ground = ground.or(self.look.ground);
    }
}

fn parts_of(color: Prop<Rgba>) -> (Option<Rgba>, Option<ReadColor>) {
    match color {
        Prop::Fixed(color) => (Some(color), None),
        Prop::Reactive(read) => (None, Some(read)),
    }
}

pub(crate) fn take_inks(spans: &mut [Span]) -> Vec<(usize, Inks)> {
    let all = spans.iter_mut().enumerate();
    all.filter(|(_, span)| span.inks.are_told())
        .map(|(number, span)| (number, std::mem::take(&mut span.inks)))
        .collect()
}

#[diagnostic::do_not_recommend]
impl<const N: usize> IntoProp<Vec<Span>, Fixed> for [Span; N] {
    fn into_prop(self) -> PropBox<Vec<Span>> {
        PropBox(Prop::Fixed(self.into()))
    }
}

/// A text made of spans.
#[track_caller]
pub fn rich<Kind>(spans: impl IntoProp<Vec<Span>, Kind>) -> Element {
    let parts = Parts::Spans(spans.into_prop().0);
    text_element(TextContent::Parts(Box::new(parts)), 16.0)
}
