//! Fields to write in, and texts to select.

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

/// What Enter calls in a `text_input`, with its text.
pub(crate) type Submit = Box<dyn FnMut(&str)>;

/// What a field shows and writes to, if anywhere, what it shows while empty, and what Enter calls.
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

    /// Takes the color and the tint of its text; what is shown has one of its own while it is empty.
    fn take_color(&mut self, text: &mut TextSpec) {
        match std::mem::replace(&mut text.color, Prop::Fixed(self.ink)) {
            Prop::Fixed(ink) => (self.ink, text.color) = (ink, Prop::Fixed(ink)),
            Prop::Reactive(inks) => self.inks = Some(inks),
        }
        self.tint = text.face.as_ref().and_then(|face| face.tint);
    }

    /// How tall so many lines of its text are, at the size the user has texts at.
    fn rows_of(&self, text: &TextSpec) -> impl Fn(u32) -> Length + Copy + 'static {
        let natural = || TextStyle::new(text.size, self.ink).line_height;
        let line = text.line_height.unwrap_or_else(natural);
        move |count| Length::Points((line * crate::text_scale()).round() * count as f32)
    }
}

/// A one-line field that shows and writes `value`, with the text properties of `text`.
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    element.field = Some(Box::new(FieldSpec::new(shows, Some(value))));
    element
}

/// A field that wraps `value` and grows with it, up to `max_lines`, where Enter breaks the line.
pub fn text_area(value: Signal<String>) -> Element {
    let mut element = text_input(value);
    if let Some(field) = &mut element.field {
        field.multiline = true;
    }
    element
}

impl Element {
    /// Takes a field out of its element and leaves its text inside, in a scroll element if it scrolls.
    pub(crate) fn take_field(&mut self) -> Option<Box<FieldSpec>> {
        let mut field = self.field.take()?;
        let mut text = self.text.take()?;
        field.take_color(&mut text);
        let most = text.max_lines.take();
        let rows = field.rows_of(&text);
        let mut words = flex(Axis::Across);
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

    /// The lines a `text_area` has room for even when its text has fewer.
    pub fn min_lines(mut self, lines: u32) -> Self {
        if let Some(field) = &mut self.field {
            field.min_lines = lines.max(1);
        }
        self
    }

    /// What a field shows, fainter, while it is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Some(field) = &mut self.field {
            field.placeholder = text.into();
        }
        self
    }

    /// Called with the text of a field on Enter, which takes command as well in a `text_area`.
    pub fn on_submit(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        if let Some(field) = &mut self.field {
            field.on_submit = Some(Box::new(handler));
        }
        self
    }

    /// Gives a field the focus, or takes it, as `focused` is set; it follows as the user moves it.
    pub fn focused(mut self, focused: Signal<bool>) -> Self {
        if let Some(field) = &mut self.field {
            field.focused = Some(focused);
        }
        self
    }

    /// The kind of text a field takes, for the soft keyboard of the platform.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        if let Some(field) = &mut self.field {
            field.keyboard = keyboard;
        }
        self
    }

    /// The color of a field's caret, of what is selected and of its handles; its text's, if not set.
    pub fn tint(self, color: Rgba) -> Self {
        self.face(|face| face.tint = Some(color))
    }

    /// Shows a mark per character of a `text_input`, which is then neither copied nor read out.
    pub fn secure(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.secure = true;
        }
        self
    }

    /// Has a field take no writing: it is selected and copied, and brings no keyboard nor caret.
    pub fn read_only(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.writes = None;
        }
        self
    }

    /// Lets a `text` be selected and copied, as a `text_area` that is `read_only`.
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

/// A line that goes on past the sides of the field, which the caret takes it along.
fn in_one_line(mut words: Element) -> Element {
    words.layout.set(Side::LeastWidth, Length::Part(1.0));
    let mut inside = horizontal_scroll().overscroll(false).child(words);
    inside.layout.grow = 1.0;
    inside.layout.align = Align::Center;
    inside
}

/// Lines that wrap in the field, which is as tall as they are.
fn as_tall_as_written(
    mut words: Element,
    least: u32,
    rows: impl Fn(u32) -> Length + 'static,
) -> Element {
    (words.layout.grow, words.layout.shrink) = (1.0, 1.0);
    words.layout.set(Side::LeastWidth, Length::Points(0.0));
    let lines = move |style: &mut Style| style.set(Side::LeastHeight, rows(least));
    words.restyles.push(Box::new(lines));
    words
}

/// Lines that wrap in the field and scroll there past the most it shows.
fn within_lines(
    words: Element,
    [least, most]: [u32; 2],
    rows: impl Fn(u32) -> Length + 'static,
) -> Element {
    let mut inside = scroll().child(words);
    inside.layout.grow = 1.0;
    inside.layout.set(Side::LeastWidth, Length::Points(0.0));
    inside.restyles.push(Box::new(move |style: &mut Style| {
        style.set(Side::LeastHeight, rows(least));
        style.set(Side::MostHeight, rows(most.max(least)));
    }));
    inside
}
