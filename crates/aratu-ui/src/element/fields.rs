//! Text fields and selectable text.

use aratu_layout::{Align, Axis, Length, Side, Style};
use aratu_reactive::Signal;
use aratu_scene::Rgba;
use aratu_shell::Keyboard;
use aratu_text::TextStyle;

use super::lists::{horizontal_scroll, scroll};
use super::props::Prop;
use super::texts::{Content, TextSpec, text};
use super::{Element, flex};
use crate::host::fields::marks::CARET_WIDTH;

pub(crate) type Submit = Box<dyn FnMut(&str)>;

pub(crate) struct FieldSpec {
    pub(crate) shows: Prop<String>,
    pub(crate) writes: Option<Signal<String>>,
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) placeholder: String,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) keyboard: Keyboard,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) min_lines: u32,
    pub(crate) ink: Rgba,
    pub(crate) inks: Option<Box<dyn Fn() -> Rgba>>,
    pub(crate) tint: Option<Rgba>,
}

impl FieldSpec {
    fn new(shows: Prop<String>, writes: Option<Signal<String>>) -> Self {
        Self {
            shows,
            writes,
            focused: None,
            placeholder: String::new(),
            on_submit: None,
            keyboard: Keyboard::Text,
            secure: false,
            multiline: false,
            min_lines: 1,
            ink: Rgba::BLACK,
            inks: None,
            tint: None,
        }
    }

    fn take_color(&mut self, text: &mut TextSpec) {
        match std::mem::replace(&mut text.color, Prop::Fixed(self.ink)) {
            Prop::Fixed(ink) => (self.ink, text.color) = (ink, Prop::Fixed(ink)),
            Prop::Reactive(inks) => self.inks = Some(inks),
        }
        self.tint = text.face.as_ref().and_then(|face| face.tint);
    }

    fn rows_of(&self, text: &TextSpec) -> impl Fn(u32) -> Length + Copy + 'static {
        let natural = || TextStyle::new(text.size, self.ink).line_height;
        let line = text.line_height.unwrap_or_else(natural);
        move |count| Length::Points((line * crate::text_scale()).round() * count as f32)
    }
}

/// A one-line text field that edits `value`. It takes the style properties of `text`.
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    element.field = Some(Box::new(FieldSpec::new(shows, Some(value))));
    element
}

/// A multiline text field that edits `value` and grows with it, up to `max_lines`.
pub fn text_area(value: Signal<String>) -> Element {
    let mut element = text_input(value);
    if let Some(field) = &mut element.field {
        field.multiline = true;
    }
    element
}

impl Element {
    pub(crate) fn take_field(&mut self) -> Option<Box<FieldSpec>> {
        let mut field = self.field.take()?;
        let mut text = self.text.take()?;
        field.take_color(&mut text);
        let most = text.max_lines.take();
        let rows = field.rows_of(&text);
        let mut words = flex(Axis::Horizontal);
        words.text = Some(text);
        words.background = Some(Prop::Fixed(Rgba::TRANSPARENT));
        if field.writes.is_some() {
            words.layout.padding[2] = CARET_WIDTH;
        }
        self.children.push(match (field.multiline, most) {
            (false, _) => in_one_line(words),
            (true, None) => as_tall_as_written(words, field.min_lines, rows),
            (true, Some(most)) => within_lines(words, [field.min_lines, most], rows),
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

    /// Called with the text of the field on Enter, or on Command+Enter in a `text_area`.
    pub fn on_submit(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        if let Some(field) = &mut self.field {
            field.on_submit = Some(Box::new(handler));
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

    /// Sets the kind of soft keyboard shown for the field.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        if let Some(field) = &mut self.field {
            field.keyboard = keyboard;
        }
        self
    }

    /// Sets the color of the caret, the selection and its handles. The default is the text color.
    pub fn tint(self, color: Rgba) -> Self {
        self.face(|face| face.tint = Some(color))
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
            field.writes = None;
        }
        self
    }

    /// Allows a `text` to be selected and copied.
    pub fn selectable(mut self) -> Self {
        let text = self.text.as_mut().filter(|_| self.field.is_none());
        let Some(Content::Words(words)) = text.map(|text| &mut text.content) else {
            return self;
        };
        let shows = std::mem::replace(words, Prop::Fixed(String::new()));
        self.field = Some(Box::new(FieldSpec {
            multiline: true,
            ..FieldSpec::new(shows, None)
        }));
        self
    }
}

fn in_one_line(mut words: Element) -> Element {
    words.layout.set(Side::MinWidth, Length::Fraction(1.0));
    let mut inside = horizontal_scroll().overscroll(false).child(words);
    inside.layout.grow = 1.0;
    inside.layout.align = Align::Center;
    inside
}

fn as_tall_as_written(
    mut words: Element,
    least: u32,
    rows: impl Fn(u32) -> Length + 'static,
) -> Element {
    (words.layout.grow, words.layout.shrink) = (1.0, 1.0);
    words.layout.set(Side::MinWidth, Length::Points(0.0));
    let lines = move |style: &mut Style| style.set(Side::MinHeight, rows(least));
    words.restyles.push(Box::new(lines));
    words
}

fn within_lines(
    words: Element,
    [least, most]: [u32; 2],
    rows: impl Fn(u32) -> Length + 'static,
) -> Element {
    let mut inside = scroll().child(words);
    inside.layout.grow = 1.0;
    inside.layout.set(Side::MinWidth, Length::Points(0.0));
    inside.restyles.push(Box::new(move |style: &mut Style| {
        style.set(Side::MinHeight, rows(least));
        style.set(Side::MaxHeight, rows(most.max(least)));
    }));
    inside
}
