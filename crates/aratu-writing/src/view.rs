//! A text with styles that is only read.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use aratu_ui::{Boxes, Element, Ignorable, IntoProp, KeptBox, KeptLink, kept_text, untrack};

use crate::RichText;
use crate::mark::Style;
use crate::shown::composer;

type OnTap = Rc<RefCell<dyn FnMut(&str)>>;
type OnCheck = RefCell<Box<dyn FnMut(RichText)>>;

struct BoxesOfView {
    text: Rc<dyn Fn() -> RichText>,
    on_check: Option<OnCheck>,
}

impl Boxes for BoxesOfView {
    fn all(&self) -> Vec<KeptBox> {
        untrack(|| (self.text)()).boxes()
    }

    fn take_taps(&self) -> bool {
        self.on_check.is_some()
    }

    fn tap(&self, line: usize) {
        if let Some(on_check) = &self.on_check {
            let mut text = untrack(|| (self.text)());
            text.check(line);
            on_check.borrow_mut()(text);
        }
    }
}

/// A text that is being described. It becomes an element when it is given to a parent.
#[must_use = "a text does nothing until it is a child of an element"]
pub struct RichView {
    text: Box<dyn Fn() -> RichText>,
    on_link: Option<OnTap>,
    on_mention: Option<OnTap>,
    on_check: Option<OnCheck>,
}

/// Shows a text with its headings, its lists and its links, as `rich_area` does while it is written.
pub fn rich_text<Kind>(text: impl IntoProp<RichText, Kind>) -> RichView {
    RichView {
        text: text.into_reader(),
        on_link: None,
        on_mention: None,
        on_check: None,
    }
}

fn on_tap<R: Ignorable>(mut handler: impl FnMut(&str) -> R + 'static) -> OnTap {
    Rc::new(RefCell::new(move |told: &str| {
        handler(told);
    }))
}

impl RichView {
    /// Called with the address of a link that is tapped, as for `open_url`.
    pub fn on_link<R: Ignorable>(mut self, handler: impl FnMut(&str) -> R + 'static) -> Self {
        self.on_link = Some(on_tap(handler));
        self
    }

    /// Called with what a name that is tapped stands for.
    pub fn on_mention<R: Ignorable>(mut self, handler: impl FnMut(&str) -> R + 'static) -> Self {
        self.on_mention = Some(on_tap(handler));
        self
    }

    /// Called when a box is tapped, with the text as it is then: `on_check(move |changed| list.set(changed))`.
    pub fn on_check<R: Ignorable>(
        mut self,
        mut handler: impl FnMut(RichText) -> R + 'static,
    ) -> Self {
        let handler = move |text: RichText| {
            handler(text);
        };
        self.on_check = Some(RefCell::new(Box::new(handler)));
        self
    }
}

impl From<RichView> for Element {
    #[track_caller]
    fn from(view: RichView) -> Self {
        let RichView {
            text,
            on_link,
            on_mention,
            on_check,
        } = view;
        let text: Rc<dyn Fn() -> RichText> = text.into();
        let boxes = BoxesOfView {
            text: Rc::clone(&text),
            on_check,
        };
        let link_of = move |style: &Style| {
            let link = style.link.clone().zip(on_link.clone());
            let mention = || style.stands_for.clone().zip(on_mention.clone());
            let (told, handler) = link.or_else(mention)?;
            Some(KeptLink::new(move || handler.borrow_mut()(&told)))
        };
        let links = move |text: &RichText| -> Vec<(Range<usize>, KeptLink)> {
            let runs = text.runs();
            runs.filter_map(|(run, style)| Some((run, link_of(style)?)))
                .collect()
        };
        kept_text(composer(move || text(), links, Rc::new(boxes), || None))
    }
}
