//! Text fields and selectable text.

use std::num::NonZeroU32;
use std::rc::Rc;

use aratu_layout::{Align, Axis, Length, Side};
use aratu_reactive::{Ignorable, Signal, memo, untrack};
use aratu_scene::Rgba;
use aratu_shell::{Autofill, Capitalize, Cx, Keyboard, ReturnKey};

use super::lists::{horizontal_scroll, scroll};
use super::props::{IntoProp, Prop};
use super::texts::{TextContent, TextSpec, text};
use super::{Element, flex};
use crate::host::environment::{window_safe_area, window_size};
use crate::host::fields::caret::CARET_WIDTH;
use crate::host::fields::field::mask;
use crate::host::fields::hooks::{self, FormHooks};
use crate::host::kept::Written;
use crate::host::labels::height_of_rows;
use crate::host::text_input;
use crate::kept_text::Keeper;
use crate::selection::Selection;

const MOST_OF_WHAT_IS_LEFT: f32 = 0.6;

pub(crate) type Submit = Box<dyn FnMut(&str)>;

// Where what is typed goes: to a signal, or to who keeps the text.
#[derive(Clone)]
pub(crate) enum Target {
    Plain(Signal<String>),
    Kept(Rc<dyn Keeper>, Written),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TypingSpec {
    pub(crate) autofill: Option<Autofill>,
    pub(crate) keyboard: Option<Keyboard>,
    pub(crate) capitalize: Option<Capitalize>,
    pub(crate) autocorrect: Option<bool>,
}

pub(crate) struct FieldSpec {
    pub(crate) value: Prop<String>,
    pub(crate) target: Option<Target>,
    pub(crate) tell: fn(&mut Cx),
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) selection: Option<Signal<Selection>>,
    pub(crate) placeholder: String,
    pub(crate) placeholder_color: Option<Prop<Rgba>>,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) on_blur: Option<Submit>,
    pub(crate) typing: TypingSpec,
    pub(crate) hooks: Option<&'static FormHooks>,
    pub(crate) return_key: Option<ReturnKey>,
    pub(crate) secure: bool,
    pub(crate) revealed: Option<Prop<bool>>,
    pub(crate) multiline: bool,
    pub(crate) shows_parts: bool,
    pub(crate) min_lines: u32,
    pub(crate) color: Option<Rgba>,
    pub(crate) reactive_color: Option<Box<dyn Fn() -> Rgba>>,
    pub(crate) tint: Option<Prop<Rgba>>,
    pub(crate) selection_color: Option<Prop<Rgba>>,
}

impl FieldSpec {
    pub(crate) fn new(shows: Prop<String>, writes: Option<Target>) -> Self {
        Self {
            value: shows,
            target: writes,
            tell: text_input::tell,
            focused: None,
            selection: None,
            placeholder: String::new(),
            placeholder_color: None,
            on_submit: None,
            on_blur: None,
            typing: TypingSpec::default(),
            hooks: None,
            return_key: None,
            secure: false,
            revealed: None,
            multiline: false,
            shows_parts: false,
            min_lines: 1,
            color: None,
            reactive_color: None,
            tint: None,
            selection_color: None,
        }
    }

    fn first_text(&self) -> (String, bool) {
        let text = match &self.value {
            Prop::Fixed(text) => text.clone(),
            Prop::Reactive(read) => untrack(read),
        };
        let is_hint = text.is_empty();
        let shown = if is_hint {
            self.placeholder.clone()
        } else if self.secure {
            mask(&text)
        } else {
            text
        };
        (shown, is_hint)
    }

    fn take_color(&mut self, text: &mut TextSpec) {
        match std::mem::replace(&mut text.color, Prop::Fixed(Rgba::BLACK)) {
            Prop::Fixed(ink) => {
                self.color = text.has_color.then_some(ink);
                text.color = Prop::Fixed(ink);
            }
            Prop::Reactive(inks) => self.reactive_color = Some(inks),
        }
        if let Some(face) = &mut text.typeface {
            self.tint = face.tint.take();
            self.selection_color = face.selection_color.take();
        }
    }
}

fn room_for_rows(text: &TextSpec) -> impl Fn(u32) -> f32 + 'static {
    let (style, max_scale) = (text.style(), text.max_scale);
    move |count| height_of_rows(style, max_scale, count)
}

/// A one-line text field that edits `value`. It takes the style properties of `text`.
#[track_caller]
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    let target = Target::Plain(value);
    element.field = Some(Box::new(FieldSpec::new(shows, Some(target))));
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
        let most = text.max_lines.take().map(NonZeroU32::get);
        let mut has_hint = false;
        if !field.shows_parts {
            let (shown, is_hint) = field.first_text();
            text.content = TextContent::Text(Prop::Fixed(shown));
            has_hint = is_hint && !field.multiline;
            text.max_lines = has_hint.then_some(NonZeroU32::MIN);
        }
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
            (false, _) => single_line(words, has_hint),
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
    pub fn min_lines(self, lines: u32) -> Self {
        self.with_field("min_lines", |field| field.min_lines = lines.max(1))
    }

    /// Sets the text shown while the field is empty.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        self.with_field("placeholder", |field| field.placeholder = text.into())
    }

    /// Sets the color of the placeholder. If not set, it is the one of the text, fainter.
    pub fn placeholder_color<Kind>(self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.with_field("placeholder_color", |field| {
            field.placeholder_color = Some(color.into_prop().0);
        })
    }

    /// Called with the text of the field on Enter, or on Command+Enter in a `text_area`. Without it,
    /// Enter goes on to the next field, and ends the last one.
    pub fn on_submit<R: Ignorable>(self, mut handler: impl FnMut(&str) -> R + 'static) -> Self {
        let handler = move |text: &str| {
            handler(text);
        };
        self.with_field("on_submit", |field| {
            field.on_submit = Some(Box::new(handler));
        })
    }

    /// Called with the text of the field when it loses the focus, also if it goes away.
    pub fn on_blur<R: Ignorable>(self, mut handler: impl FnMut(&str) -> R + 'static) -> Self {
        let handler = move |text: &str| {
            handler(text);
        };
        self.with_field("on_blur", |field| field.on_blur = Some(Box::new(handler)))
    }

    /// Binds the focus of the field to a signal, both ways.
    pub fn focused(self, focused: Signal<bool>) -> Self {
        self.with_field("focused", |field| field.focused = Some(focused))
    }

    /// Binds what is selected in the field to a signal, both ways. A place that the text does not
    /// have becomes the nearest one.
    pub fn selection(self, selection: Signal<Selection>) -> Self {
        self.with_field("selection", |field| field.selection = Some(selection))
    }

    /// Sets the color behind what is selected in a field, or in a text that is `selectable`. If not
    /// set, it is the `tint` at a quarter of its opacity.
    pub fn selection_color<Kind>(self, color: impl IntoProp<Rgba, Kind>) -> Self {
        let color = Some(color.into_prop().0);
        self.with_typeface("selection_color", |face| face.selection_color = color)
    }

    /// Says what the field is for, so that the phone offers what it knows, and saves a password. If not set,
    /// a `secure` field takes a password, two of them a new one, and the field before them the user name.
    pub fn autofill(self, autofill: Autofill) -> Self {
        self.with_field("autofill", |field| {
            field.typing.autofill = Some(autofill);
            field.secure |= autofill.is_password();
            field.hooks = Some(hooks::ALL);
        })
    }

    /// Sets the kind of soft keyboard shown for the field. If not set, it is the one for what the field is for.
    pub fn keyboard(self, keyboard: Keyboard) -> Self {
        self.with_field("keyboard", |field| {
            field.typing.keyboard = Some(keyboard);
            field.hooks = Some(hooks::ALL);
        })
    }

    /// Sets which letters the soft keyboard starts in capitals. If not set, they are those of
    /// sentences in a field of plain text, and none in the others.
    pub fn capitalize(self, capitalize: Capitalize) -> Self {
        self.with_field("capitalize", |field| {
            field.typing.capitalize = Some(capitalize);
        })
    }

    /// Sets what the return key of the soft keyboard says. If not set, it says that it goes on to the
    /// next field or ends the last one, which it does unless there is an `on_submit`.
    pub fn return_key(self, key: ReturnKey) -> Self {
        self.with_field("return_key", |field| field.return_key = Some(key))
    }

    /// Sets whether the system corrects what is typed. If not set, it does in a field of plain text,
    /// and not in the others. What is typed in a `secure` field is never corrected.
    pub fn autocorrect(self, autocorrect: bool) -> Self {
        self.with_field("autocorrect", |field| {
            field.typing.autocorrect = Some(autocorrect);
        })
    }

    /// Hides the characters of a `text_input`, which can no longer be copied or read aloud.
    pub fn secure(self) -> Self {
        self.with_field("secure", |field| {
            field.secure = true;
            field.hooks = Some(hooks::ALL);
        })
    }

    /// Shows the characters of a `secure` field while `revealed` is true, on the screen and to a screen
    /// reader. The caret stays where it is, and the keyboard still takes it for a password.
    pub fn revealed<Kind>(self, revealed: impl IntoProp<bool, Kind>) -> Self {
        self.with_field("revealed", |field| {
            field.revealed = Some(revealed.into_prop().0);
        })
    }

    /// Makes the field read-only: its text can still be selected and copied.
    pub fn read_only(self) -> Self {
        self.with_field("read_only", |field| field.target = None)
    }

    /// Allows a `text` or a `rich` to be selected and copied.
    pub fn selectable(mut self) -> Self {
        let is_plain = self.field.is_none();
        let text = self.text.as_mut().filter(|_| is_plain);
        let nothing = Prop::Fixed(String::new());
        let (shows, shows_parts) = match text.map(|text| &mut text.content) {
            Some(TextContent::Text(words)) => (std::mem::replace(words, nothing), false),
            Some(TextContent::Parts(_)) => (nothing, true),
            Some(TextContent::Icon(_)) | None => return self,
        };
        self.field = Some(Box::new(FieldSpec {
            multiline: true,
            shows_parts,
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

// A hint ends in sight, with an ellipsis. What is written goes on past the edge.
pub(crate) fn widest_line(is_hint: bool) -> Length {
    if is_hint {
        Length::Fraction(1.0)
    } else {
        Length::Auto
    }
}

fn single_line(mut words: Element, is_hint: bool) -> Element {
    words.layout.set(Side::MinWidth, Length::Fraction(1.0));
    words.layout.set(Side::MaxWidth, widest_line(is_hint));
    let mut inside = horizontal_scroll().overscroll(false).child(words);
    inside.layout.grow = 1.0;
    inside.layout.align = Align::Center;
    inside
}

fn auto_height(mut words: Element, least: u32, rows: impl Fn(u32) -> f32 + 'static) -> Element {
    (words.layout.grow, words.layout.shrink) = (1.0, 1.0.into());
    words.layout.set(Side::MinWidth, Length::Points(0.0));
    words.update_layout(move |style| style.set(Side::MinHeight, Length::Points(rows(least))));
    words
}

fn most_lines_over_the_keyboard(line: f32) -> u32 {
    let ([_, height], covered) = (window_size(), window_safe_area());
    if height <= 0.0 {
        return u32::MAX;
    }
    let left = height - covered.top - covered.bottom;
    (left * MOST_OF_WHAT_IS_LEFT / line.max(1.0)) as u32
}

fn scrolling_lines(
    words: Element,
    [least, most]: [u32; 2],
    rows: impl Fn(u32) -> f32 + 'static,
) -> Element {
    let mut inside = scroll().child(words);
    inside.layout.grow = 1.0;
    inside.layout.set(Side::MinWidth, Length::Points(0.0));
    let heights = memo(move || {
        let most = most.min(most_lines_over_the_keyboard(rows(1))).max(least);
        [least, most].map(&rows)
    });
    inside.update_layout(move |style| {
        let [least, most] = heights.get().map(Length::Points);
        style.set(Side::MinHeight, least);
        style.set(Side::MaxHeight, most);
    });
    inside
}
