//! A text field with a label and an error, and those for a number, a password, a search and a mask.

pub(crate) mod masked;
pub(crate) mod number;
mod search;
mod secret;

use aratu_ui::{
    Autofill, Capitalize, Element, Ignorable, Insets, IntoProp, IntoText, Keyboard, Phrase,
    ReturnKey, Selection, Signal, Words, column, effect, memo, signal, text, text_area, text_input,
};

use crate::disabled::{Condition, Disabled};
use crate::form::{Checked, Form};
use crate::theme;

const LINE_HEIGHT: f32 = 22.0;
const PADDING: Insets = Insets {
    left: 14.0,
    top: 13.0,
    right: 14.0,
    bottom: 13.0,
};

/// A field that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct TextField {
    input: Element,
    value: Signal<String>,
    label: Option<String>,
    error: Option<Box<dyn Fn() -> String>>,
    check: Option<Check>,
    checked: Option<Checked>,
    is_focused: Signal<bool>,
    disabled: Option<Condition>,
    on_submit: Option<Submit>,
    selection: Option<Signal<Selection>>,
    follow_mask: Option<FollowMask>,
    is_search: bool,
    is_secret: bool,
}

type Submit = Box<dyn FnMut(&str)>;
type FollowMask = Box<dyn FnOnce(Signal<Selection>)>;

struct Check {
    form: Form,
    problem_in: ProblemIn,
}

type ProblemIn = Box<dyn Fn(&str) -> Option<String>>;

/// A field for one line of text. The return key goes on to the next field, and ends the last one.
#[track_caller]
pub fn text_field(value: Signal<String>) -> TextField {
    TextField::around(text_input(value), value)
}

/// A field for a longer text, three lines tall at first, which grows with it.
#[track_caller]
pub fn multiline_text_field(value: Signal<String>) -> TextField {
    TextField::around(text_area(value).min_lines(3), value)
}

/// A field for what to look for, with a button that clears it. The return key says that it searches,
/// calls `on_submit` and puts the keyboard away.
#[track_caller]
pub fn search_field(value: Signal<String>) -> TextField {
    let input = text_input(value)
        .autofill(Autofill::Off)
        .placeholder(Phrase::Search.text())
        .return_key(ReturnKey::Search);
    TextField {
        is_search: true,
        ..TextField::around(input, value)
    }
}

impl TextField {
    fn around(input: Element, value: Signal<String>) -> Self {
        let is_focused = signal(false);
        Self {
            input: input.focused(is_focused),
            value,
            label: None,
            error: None,
            check: None,
            checked: None,
            is_focused,
            disabled: None,
            on_submit: None,
            selection: None,
            follow_mask: None,
            is_search: false,
            is_secret: false,
        }
    }

    /// Shows a label over the field.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        self.input = self.input.accessibility_label(label.clone());
        self.label = Some(label);
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.input = self.input.placeholder(placeholder);
        self
    }

    /// Says what the field is for, such as `Autofill::OneTimeCode`, so that the phone offers what it knows,
    /// and saves a password. A `secure` field needs no word, nor the field for the user name before it.
    pub fn autofill(mut self, autofill: Autofill) -> Self {
        self.input = self.input.autofill(autofill);
        self.is_secret |= autofill.is_password();
        self
    }

    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        self.input = self.input.keyboard(keyboard);
        self
    }

    /// Sets which letters the soft keyboard starts in capitals: those of sentences, if not set, or what
    /// suits what the field is for.
    pub fn capitalize(mut self, capitalize: Capitalize) -> Self {
        self.input = self.input.capitalize(capitalize);
        self
    }

    /// Sets whether the system corrects what is typed. It does, unless the keyboard is a special one or the
    /// phone fills in the field.
    pub fn autocorrect(mut self, autocorrect: bool) -> Self {
        self.input = self.input.autocorrect(autocorrect);
        self
    }

    /// Sets what the return key says, such as `ReturnKey::Search`.
    pub fn return_key(mut self, key: ReturnKey) -> Self {
        self.input = self.input.return_key(key);
        self
    }

    /// Sets how many lines a `multiline_text_field` is tall at first, as 1 for a message.
    pub fn min_lines(mut self, lines: u32) -> Self {
        self.input = self.input.min_lines(lines);
        self
    }

    /// Limits how many lines a `multiline_text_field` grows to. It scrolls then, or before that if it would have
    /// more than three fifths of what the keyboard leaves of the window.
    pub fn max_lines(mut self, lines: u32) -> Self {
        self.input = self.input.max_lines(lines);
        self
    }

    /// Hides what is typed, for passwords. An eye at the end of the field shows it, until it is tapped
    /// again or the app is left.
    pub fn secure(mut self) -> Self {
        self.input = self.input.secure();
        self.is_secret = true;
        self
    }

    /// Called with the text on the return key, which then no longer goes on to the next field.
    pub fn on_submit<R: Ignorable>(mut self, mut handler: impl FnMut(&str) -> R + 'static) -> Self {
        self.on_submit = Some(Box::new(move |text| {
            handler(text);
        }));
        self
    }

    /// Called with the text when the field is left: by a touch on what has no tap, for another field,
    /// or as its screen closes.
    pub fn on_blur<R: Ignorable>(mut self, mut handler: impl FnMut(&str) -> R + 'static) -> Self {
        let masked = self.follow_mask.as_ref().map(|_| self.value);
        self.input = self.input.on_blur(move |text| match masked {
            Some(value) => handler(&value.get_untracked()),
            None => handler(text),
        });
        self
    }

    /// Binds whether the field is written in to a signal, both ways. Setting it opens the keyboard.
    pub fn focused(mut self, focused: Signal<bool>) -> Self {
        self.input = self.input.focused(focused);
        self.is_focused = focused;
        self
    }

    /// Binds what is selected to a signal, both ways.
    pub fn selection(mut self, selection: Signal<Selection>) -> Self {
        self.input = self.input.selection(selection);
        self.selection = Some(selection);
        self
    }

    /// Shows its text and takes no other while `disabled` is true. The return key passes over it.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }

    /// Shows what is wrong with the value, while there is such a text: an empty one and `None` are not.
    pub fn error<Kind>(mut self, error: impl IntoText<Kind>) -> Self {
        self.error = Some(error.into_text_reader());
        self
    }

    /// Shows what `problem_in` returns for the text, once the user left the field with a text in it
    /// or `form.check()` was called. A field that is disabled is right with any text.
    pub fn check<W: Words>(
        mut self,
        form: Form,
        problem_in: impl Fn(&str) -> Option<W> + 'static,
    ) -> Self {
        let problem_in = move |text: &str| problem_in(text).map(W::into_words);
        self.check = Some(Check {
            form,
            problem_in: Box::new(problem_in),
        });
        self
    }
}

impl TextField {
    fn with_mask(mut self, follow_mask: FollowMask) -> Self {
        let selection = self
            .selection
            .unwrap_or_else(|| signal(Selection::default()));
        self.input = self.input.selection(selection);
        follow_mask(selection);
        let value = self.value;
        self.on_submit = self.on_submit.map(|mut on_submit| -> Submit {
            Box::new(move |_| on_submit(&value.get_untracked()))
        });
        self
    }
}

impl Check {
    fn follow(
        self,
        value: Signal<String>,
        is_focused: Signal<bool>,
        disabled: Disabled,
    ) -> Checked {
        let problem = memo(move || {
            if disabled.holds() {
                None
            } else {
                value.with(|text| (self.problem_in)(text))
            }
        });
        let is_told = signal(false);
        let mut was_focused = false;
        effect(move || {
            let was_left = was_focused && !is_focused.get();
            was_focused = is_focused.get();
            if was_left && !value.with_untracked(String::is_empty) {
                is_told.set(true);
            }
        });
        let checked = Checked {
            problem,
            is_told,
            is_focused,
        };
        self.form.add(checked);
        checked
    }
}

impl From<TextField> for Element {
    #[track_caller]
    fn from(mut field: TextField) -> Self {
        if let Some(follow_mask) = field.follow_mask.take() {
            field = field.with_mask(follow_mask);
        }
        let is_focused = field.is_focused;
        let disabled = Disabled::when(field.disabled);
        disabled.end_focus(is_focused);
        let follow = |check: Check| check.follow(field.value, is_focused, disabled.clone());
        let checked = field.checked.or_else(|| field.check.map(follow));
        let error = field.error;
        let error = memo(move || {
            let problem = checked.and_then(Checked::told);
            problem
                .or_else(|| error.as_ref().map(|error| error()))
                .unwrap_or_default()
        });
        let is_search = field.is_search;
        let outline = move || {
            let shown = theme::shown();
            let colors = shown.colors;
            match (error.with(String::is_empty), is_focused.get()) {
                (false, _) => colors.danger,
                (true, true) => colors.accent,
                (true, false) if is_search => {
                    shown.seen_instead_of(colors.border.with_opacity(0.0))
                }
                (true, false) => colors.border,
            }
        };
        let ground = if is_search {
            theme::field
        } else {
            theme::surface
        };
        let on_submit = if is_search {
            Some(and_leave(is_focused, field.on_submit))
        } else {
            field.on_submit
        };
        let mut input = field
            .input
            .font_size(16.0)
            .line_height(LINE_HEIGHT)
            .color(theme::text)
            .shrink(0.0)
            .radius(theme::radius())
            .border(1.5, outline);
        input = if is_search {
            input.background(theme::field)
        } else {
            input.background(theme::surface)
        };
        if let Some(on_submit) = on_submit {
            input = input.on_submit(on_submit);
        }
        let input = disabled.mute(input, theme::text, theme::muted_text);
        let input = disabled.fill(input, ground, theme::field);
        let input = disabled.tell(disabled.keep_fingers_out(input));
        let input = if is_search {
            search::around(input, field.value, is_focused, &disabled)
        } else if field.is_secret {
            let is_shown = signal(false);
            secret::around(input.revealed(is_shown), is_shown, PADDING, &disabled)
        } else {
            input.padding_edges(PADDING)
        };
        let label = field.label.map(|label| small(label).color(theme::text));
        let label = label.map(|label| disabled.mute(label, theme::text, theme::muted_text));
        let message = small(error)
            .color(theme::danger)
            .hidden(move || error.with(String::is_empty));
        column()
            .shrink(0.0)
            .gap(6.0)
            .children(label.map(Element::accessibility_hidden))
            .child(input)
            .child(message)
    }
}

fn and_leave(is_focused: Signal<bool>, mut on_submit: Option<Submit>) -> Submit {
    Box::new(move |text| {
        if let Some(on_submit) = &mut on_submit {
            on_submit(text);
        }
        is_focused.set(false);
    })
}

fn small<Kind>(content: impl IntoText<Kind>) -> Element {
    text(content).font_size(14.0)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, Key, Modifiers, Role};

    use super::*;

    #[test]
    fn an_error_is_shown_while_the_value_is_wrong() {
        let email = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let has_at = move || email.with(|email| email.is_empty() || email.contains('@'));
            let field = text_field(email)
                .label("Email")
                .placeholder("you@example.com");
            let error = move || (!has_at()).then_some("An email has an @");
            column().fill().padding(20.0).child(field.error(error))
        });
        let field = app.find("Email").expect("a field");
        assert_eq!(field.role, Role::TextField);
        app.tap("Email");
        app.type_text("ana");
        assert!(app.read().contains(&"An email has an @".to_owned()));
        app.type_text("@example.com");
        app.settle();
        assert_eq!(app.read(), ["Email"]);
        assert_eq!(email.get(), "ana@example.com");
    }

    #[test]
    fn a_form_to_sign_in_is_filled_in_without_a_word() {
        let [email, password] = [signal(String::new()), signal(String::new())];
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column()
                .fill()
                .child(text_field(email).label("Email"))
                .child(search_field(signal(String::new())))
                .child(text_field(password).label("Password").secure())
        });
        app.tap("Password");
        let known = [(Autofill::Username, "ana"), (Autofill::Password, "tide")];
        app.autofill(&known);
        assert_eq!((email.get(), password.get()), ("ana".into(), "tide".into()));
    }

    #[test]
    fn a_form_goes_from_field_to_field() {
        let [name, note] = [signal(String::new()), signal(String::new())];
        let (writes_note, kept) = (signal(false), signal(String::new()));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let keep = move |name: &str| kept.set(name.to_owned());
            let name = text_field(name).label("Name").on_blur(keep);
            let note = multiline_text_field(note).label("Note");
            column()
                .fill()
                .child(name)
                .child(note.focused(writes_note).max_lines(4))
        });
        app.tap("Name");
        app.type_text("Ana");
        assert_eq!((kept.get(), writes_note.get()), (String::new(), false));
        app.press_key(Key::Enter, Modifiers::default());
        app.type_text("One\nTwo");
        assert_eq!((kept.get(), writes_note.get()), ("Ana".into(), true));
        assert_eq!(note.get(), "One\nTwo");
        let height = |app: &Headless| app.find("Note").expect("the field").frame[3];
        assert_eq!(height(&app), 3.0 * LINE_HEIGHT + 26.0);
        app.type_text("\n3\n4\n5\n6");
        assert_eq!(height(&app), 4.0 * LINE_HEIGHT + 26.0);
    }

    #[test]
    fn a_tap_anywhere_in_the_frame_starts_to_write() {
        let name = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column().fill().child(text_field(name).placeholder("Name"))
        });
        for (x, y) in [(2.0, 2.0), (398.0, 46.0), (200.0, 46.0)] {
            app.tap_at(x, y);
            app.type_text("a");
            app.tap_at(200.0, 400.0);
        }
        assert_eq!(name.get(), "aaa");
        let [_, _, width, height] = app.find("Name").expect("the field").frame;
        assert_eq!((width, height), (400.0, 48.0));
    }
}
