//! Text fields and selectable text.

use aratu_layout::{Align, Axis, Length, Side};
use aratu_reactive::{Signal, untrack};
use aratu_scene::Rgba;
use aratu_shell::{Capitalize, Keyboard, ReturnKey};

use super::lists::{horizontal_scroll, scroll};
use super::props::{IntoProp, Prop};
use super::texts::{TextContent, TextSpec, text};
use super::{Element, flex};
use crate::host::fields::caret::CARET_WIDTH;
use crate::host::fields::field::mask;
use crate::host::labels::height_of_rows;
use crate::selection::Selection;

pub(crate) type Submit = Box<dyn FnMut(&str)>;

pub(crate) struct FieldSpec {
    pub(crate) value: Prop<String>,
    pub(crate) target: Option<Signal<String>>,
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) selection: Option<Signal<Selection>>,
    pub(crate) placeholder: String,
    pub(crate) placeholder_color: Option<Prop<Rgba>>,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) on_blur: Option<Submit>,
    pub(crate) keyboard: Keyboard,
    pub(crate) capitalize: Option<Capitalize>,
    pub(crate) return_key: Option<ReturnKey>,
    pub(crate) autocorrect: Option<bool>,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) shows_spans: bool,
    pub(crate) min_lines: u32,
    pub(crate) color: Rgba,
    pub(crate) reactive_color: Option<Box<dyn Fn() -> Rgba>>,
    pub(crate) tint: Option<Prop<Rgba>>,
    pub(crate) selection_color: Option<Prop<Rgba>>,
}

impl FieldSpec {
    fn new(shows: Prop<String>, writes: Option<Signal<String>>) -> Self {
        Self {
            value: shows,
            target: writes,
            focused: None,
            selection: None,
            placeholder: String::new(),
            placeholder_color: None,
            on_submit: None,
            on_blur: None,
            keyboard: Keyboard::Text,
            capitalize: None,
            return_key: None,
            autocorrect: None,
            secure: false,
            multiline: false,
            shows_spans: false,
            min_lines: 1,
            color: Rgba::BLACK,
            reactive_color: None,
            tint: None,
            selection_color: None,
        }
    }

    fn first_text(&self) -> String {
        let text = match &self.value {
            Prop::Fixed(text) => text.clone(),
            Prop::Reactive(read) => untrack(read),
        };
        if text.is_empty() {
            self.placeholder.clone()
        } else if self.secure {
            mask(&text)
        } else {
            text
        }
    }

    fn take_color(&mut self, text: &mut TextSpec) {
        match std::mem::replace(&mut text.color, Prop::Fixed(self.color)) {
            Prop::Fixed(ink) => (self.color, text.color) = (ink, Prop::Fixed(ink)),
            Prop::Reactive(inks) => self.reactive_color = Some(inks),
        }
        if let Some(face) = &mut text.typeface {
            self.tint = face.tint.take();
            self.selection_color = face.selection_color.take();
        }
    }
}

fn room_for_rows(text: &TextSpec) -> impl Fn(u32) -> Length + 'static {
    let style = text.style();
    move |count| Length::Points(height_of_rows(style, count))
}

/// A one-line text field that edits `value`. It takes the style properties of `text`.
#[track_caller]
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    element.field = Some(Box::new(FieldSpec::new(shows, Some(value))));
    element
}

/// A multiline text field that edits `value` and grows with it, up to `max_lines`.
#[track_caller]
pub fn text_area(value: Signal<String>) -> Element {
    let mut element = text_input(value);
    if let Some(field) = &mut element.field {
        field.multiline = true;
    }
    element
}

impl Element {
    pub(crate) fn extract_field(&mut self) -> Option<Box<FieldSpec>> {
        let mut field = self.field.take()?;
        let mut text = self.text.take()?;
        field.take_color(&mut text);
        if !field.shows_spans {
            text.content = TextContent::Text(Prop::Fixed(field.first_text()));
        }
        let most = text.max_lines.take();
        let rows = room_for_rows(&text);
        let mut words = flex(Axis::Horizontal);
        words.text = Some(text);
        words.background = Some(Prop::Fixed(Rgba::TRANSPARENT));
        let is_edited = field.target.is_some();
        if is_edited {
            let caret = Length::Points(CARET_WIDTH);
            words.layout.set(Side::PaddingRight, caret);
        }
        let shown = match (field.multiline, most) {
            (false, _) => single_line(words),
            (true, None) => auto_height(words, field.min_lines, rows),
            (true, Some(most)) => scrolling_lines(words, [field.min_lines, most], rows),
        };
        self.push(if is_edited {
            with_caret_past_the_end(shown)
        } else {
            shown
        });
        Some(field)
    }

    /// Sets the least number of lines a `text_area` is tall.
    pub fn min_lines(mut self, lines: u32) -> Self {
        if let Some(field) = &mut self.field {
            field.min_lines = lines.max(1);
        }
        self
    }

    /// Sets the text shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Some(field) = &mut self.field {
            field.placeholder = text.into();
        }
        self
    }

    /// Sets the color of the placeholder. If not set, it is the one of the text, fainter.
    pub fn placeholder_color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        if let Some(field) = &mut self.field {
            field.placeholder_color = Some(color.into_prop().0);
        }
        self
    }

    /// Called with the text of the field on Enter, or on Command+Enter in a `text_area`. Without it,
    /// Enter goes on to the next field, and ends the last one.
    pub fn on_submit(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        if let Some(field) = &mut self.field {
            field.on_submit = Some(Box::new(handler));
        }
        self
    }

    /// Called with the text of the field when it loses the focus, also if it goes away.
    pub fn on_blur(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        if let Some(field) = &mut self.field {
            field.on_blur = Some(Box::new(handler));
        }
        self
    }

    /// Binds the focus of the field to a signal, both ways.
    pub fn focused(mut self, focused: Signal<bool>) -> Self {
        if let Some(field) = &mut self.field {
            field.focused = Some(focused);
        }
        self
    }

    /// Binds what is selected in the field to a signal, both ways. A place that the text does not
    /// have becomes the nearest one.
    pub fn selection(mut self, selection: Signal<Selection>) -> Self {
        if let Some(field) = &mut self.field {
            field.selection = Some(selection);
        }
        self
    }

    /// Sets the color behind what is selected in a field, or in a text that is `selectable`. If not
    /// set, it is the `tint` at a quarter of its opacity.
    pub fn selection_color<Kind>(self, color: impl IntoProp<Rgba, Kind>) -> Self {
        let color = Some(color.into_prop().0);
        self.update_typeface(|face| face.selection_color = color)
    }

    /// Sets the kind of soft keyboard shown for the field.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        if let Some(field) = &mut self.field {
            field.keyboard = keyboard;
        }
        self
    }

    /// Sets which letters the soft keyboard starts in capitals. If not set, they are those of
    /// sentences in a field of plain text, and none in the others.
    pub fn capitalize(mut self, capitalize: Capitalize) -> Self {
        if let Some(field) = &mut self.field {
            field.capitalize = Some(capitalize);
        }
        self
    }

    /// Sets what the return key of the soft keyboard says. If not set, it says that it goes on to the
    /// next field or ends the last one, which it does unless there is an `on_submit`.
    pub fn return_key(mut self, key: ReturnKey) -> Self {
        if let Some(field) = &mut self.field {
            field.return_key = Some(key);
        }
        self
    }

    /// Sets whether the system corrects what is typed. If not set, it does in a field of plain text,
    /// and not in the others. What is typed in a `secure` field is never corrected.
    pub fn autocorrect(mut self, autocorrect: bool) -> Self {
        if let Some(field) = &mut self.field {
            field.autocorrect = Some(autocorrect);
        }
        self
    }

    /// Hides the characters of a `text_input`, which can no longer be copied or read aloud.
    pub fn secure(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.secure = true;
        }
        self
    }

    /// Makes the field read-only: its text can still be selected and copied.
    pub fn read_only(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.target = None;
        }
        self
    }

    /// Allows a `text` or a `rich` to be selected and copied.
    pub fn selectable(mut self) -> Self {
        let is_plain = self.field.is_none();
        let text = self.text.as_mut().filter(|_| is_plain);
        let nothing = Prop::Fixed(String::new());
        let (shows, shows_spans) = match text.map(|text| &mut text.content) {
            Some(TextContent::Text(words)) => (std::mem::replace(words, nothing), false),
            Some(TextContent::Spans(_)) => (nothing, true),
            Some(TextContent::Icon(_)) | None => return self,
        };
        self.field = Some(Box::new(FieldSpec {
            multiline: true,
            shows_spans,
            ..FieldSpec::new(shows, None)
        }));
        self
    }
}

// A field is as wide as its words, as those of the system, and the caret after the last letter shows.
fn with_caret_past_the_end(mut shown: Element) -> Element {
    let past = Length::Points(-CARET_WIDTH);
    shown.layout.set(Side::MarginRight, past);
    shown
}

fn single_line(mut words: Element) -> Element {
    words.layout.set(Side::MinWidth, Length::Fraction(1.0));
    let mut inside = horizontal_scroll().overscroll(false).child(words);
    inside.layout.grow = 1.0;
    inside.layout.align = Align::Center;
    inside
}

fn auto_height(mut words: Element, least: u32, rows: impl Fn(u32) -> Length + 'static) -> Element {
    (words.layout.grow, words.layout.shrink) = (1.0, 1.0);
    words.layout.set(Side::MinWidth, Length::Points(0.0));
    words.update_layout(move |style| style.set(Side::MinHeight, rows(least)));
    words
}

fn scrolling_lines(
    words: Element,
    [least, most]: [u32; 2],
    rows: impl Fn(u32) -> Length + 'static,
) -> Element {
    let mut inside = scroll().child(words);
    inside.layout.grow = 1.0;
    inside.layout.set(Side::MinWidth, Length::Points(0.0));
    inside.update_layout(move |style| {
        style.set(Side::MinHeight, rows(least));
        style.set(Side::MaxHeight, rows(most.max(least)));
    });
    inside
}
