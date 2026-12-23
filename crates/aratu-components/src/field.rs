//! A text field with a label and an error.

use aratu_ui::{Element, Insets, IntoProp, Keyboard, Signal, column, signal, text, text_input};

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
    label: Option<String>,
    error: Option<Box<dyn Fn() -> Option<String>>>,
    is_focused: Signal<bool>,
}

/// A field for one line of text.
pub fn text_field(value: Signal<String>) -> TextField {
    let is_focused = signal(false);
    TextField {
        input: text_input(value).focused(is_focused),
        label: None,
        error: None,
        is_focused,
    }
}

impl TextField {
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

    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        self.input = self.input.keyboard(keyboard);
        self
    }

    /// Hides what is typed, for passwords.
    pub fn secure(mut self) -> Self {
        self.input = self.input.secure();
        self
    }

    pub fn on_submit(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        self.input = self.input.on_submit(handler);
        self
    }

    /// Shows what is wrong with the value, while `error` has something.
    pub fn error<Kind>(mut self, error: impl IntoProp<Option<String>, Kind>) -> Self {
        self.error = Some(error.into_reader());
        self
    }
}

impl From<TextField> for Element {
    #[track_caller]
    fn from(field: TextField) -> Self {
        let error = aratu_ui::memo(move || field.error.as_ref().and_then(|error| error()));
        let is_focused = field.is_focused;
        let outline = move || {
            let colors = theme::colors();
            match (error.with(Option::is_some), is_focused.get()) {
                (true, _) => colors.danger,
                (false, true) => colors.accent,
                (false, false) => colors.border,
            }
        };
        let input = field
            .input
            .font_size(16.0)
            .line_height(LINE_HEIGHT)
            .color(theme::text)
            .shrink(0.0)
            .padding_edges(PADDING)
            .radius(theme::radius())
            .border(1.5, outline)
            .background(theme::surface);
        let label = field.label.map(|label| small(label).color(theme::text));
        let message = small(move || error.get().unwrap_or_default())
            .color(theme::danger)
            .hidden(move || error.with(Option::is_none));
        column()
            .shrink(0.0)
            .gap(6.0)
            .children(label.map(Element::accessibility_hidden))
            .child(input)
            .child(message)
    }
}

fn small<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text(content).font_size(14.0)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, Role};

    use super::*;

    #[test]
    fn an_error_is_shown_while_the_value_is_wrong() {
        let email = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let has_at = move || email.with(|email| email.is_empty() || email.contains('@'));
            let field = text_field(email)
                .label("Email")
                .placeholder("you@example.com");
            let error = move || (!has_at()).then(|| "An email has an @".to_owned());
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
