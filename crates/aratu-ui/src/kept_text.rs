//! A text that another crate keeps, as one with styles, and that shows itself in a paragraph.

use std::ops::Range;
use std::rc::Rc;

use aratu_reactive::{Ignorable, Signal};
use aratu_shell::{Key, Modifiers, StyledInput};
use aratu_text::{Paragraph, TextSystem};

use crate::Element;
use crate::element::fields::{FieldSpec, Target};
use crate::element::props::Prop;
use crate::element::texts::{TextContent, text_element};
use crate::host::gestures::handlers::TapHandler;
use crate::host::kept;
use crate::rich::Parts;
use crate::selection::Selection;

type Show = Box<dyn FnOnce(&mut TextSystem, &mut Paragraph, &str)>;

/// A text as it is now: its letters, how a paragraph comes to show it, which letters stay together, its
/// links and its boxes. The paragraph shows the hint that `show` gets while there is no letter.
#[doc(hidden)]
pub struct Composition {
    pub text: String,
    pub show: Show,
    pub objects: Vec<Range<usize>>,
    pub links: Vec<(Range<usize>, KeptLink)>,
    pub boxes: Option<Rc<dyn Boxes>>,
}

/// A line that is done or not: its number, its letters, and whether it is checked.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBox {
    pub line: usize,
    pub letters: Range<usize>,
    pub is_checked: bool,
}

/// The boxes that the lines of a text have. A screen reader asks for all of them.
#[doc(hidden)]
pub trait Boxes {
    fn all(&self) -> Vec<KeptBox>;

    fn take_taps(&self) -> bool {
        true
    }

    /// Hears of a tap on the box of a line.
    fn tap(&self, line: usize);
}

/// What a tap on a link does.
#[doc(hidden)]
pub struct KeptLink(pub(crate) TapHandler);

impl KeptLink {
    pub fn new<R: Ignorable>(mut tap: impl FnMut() -> R + 'static) -> Self {
        Self(Box::new(move || {
            tap();
        }))
    }
}

/// What somebody typed, in the place of which part of the text, and where the caret was.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldEdit {
    pub range: Range<usize>,
    pub typed: String,
    pub from: usize,
}

/// Who keeps the text of a field.
#[doc(hidden)]
pub trait Keeper {
    /// Takes what was typed. Returns where the caret belongs, if the text is another one than what the
    /// field has now.
    fn edit(&self, edit: FieldEdit) -> Option<usize>;

    /// Shows what an input method has not written yet.
    fn compose(&self, at: usize, text: &str);

    /// Does what a key with Command asks for. Returns whether it is one of its own.
    fn press(&self, key: Key, modifiers: Modifiers) -> bool;

    /// Returns a part of the text as HTML, for who pastes it elsewhere.
    fn copy(&self, part: Range<usize>) -> String;

    /// Puts what was copied elsewhere, as HTML, in the place of what is selected.
    fn paste(&self, html: &str);

    /// Returns whether there is a step back, and one that was taken back.
    fn steps(&self) -> StyledInput;
}

/// A text that shows itself. It takes the style properties of `text`.
#[doc(hidden)]
#[track_caller]
pub fn kept_text(mut compose: impl FnMut() -> Composition + 'static) -> Element {
    let show = move |node| kept::show(node, compose());
    let parts = Box::new(Parts::Composed(Box::new(show)));
    text_element(TextContent::Parts(parts), 16.0)
}

/// A field of several lines whose text is kept elsewhere.
#[doc(hidden)]
#[track_caller]
pub fn kept_area(
    compose: impl FnMut() -> Composition + 'static,
    keeper: Rc<dyn Keeper>,
    selection: Signal<Selection>,
) -> Element {
    let mut element = kept_text(compose);
    let nothing = Prop::Fixed(String::new());
    element.field = Some(Box::new(FieldSpec {
        multiline: true,
        shows_parts: true,
        selection: Some(selection),
        ..FieldSpec::new(nothing, Some(Target::Kept(keeper, kept::written)))
    }));
    element
}
