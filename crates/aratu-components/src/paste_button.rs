//! A button that pastes.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Ignorable, IntoProp, PasteLook, column, copied_text, paste_control, words_of_user,
};

use crate::button::{ButtonKind, button};
use crate::disabled::Condition;
use crate::theme;

// A line for each language, with the word that an iPhone has on its own button.
const TABLE: &str = "\
en|Paste
ar|لصق
de|Einsetzen
es|Pegar
fa|جای‌گذاری
fr|Coller
he|הדבקה
hi|पेस्ट करें
id|Tempel
it|Incolla
ja|ペースト
ko|붙여넣기
nl|Plak
pl|Wklej
pt|Colar
pt-PT|Colar
ru|Вставить
th|วาง
tr|Yapıştır
uk|Вставити
ur|پیسٹ کریں
vi|Dán
zh|粘贴
zh-Hant|貼上
";

/// A button that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct PasteButton {
    kind: ButtonKind,
    is_small: bool,
    disabled: Option<Condition>,
    on_paste: Rc<RefCell<dyn FnMut(String)>>,
}

/// A button that hands over the text that was copied last, if there is one. An iPhone draws it by itself, in
/// the colors of its `kind`, and asks nobody then whether the app may paste.
pub fn paste_button<R: Ignorable>(mut on_paste: impl FnMut(String) -> R + 'static) -> PasteButton {
    PasteButton {
        kind: ButtonKind::Secondary,
        is_small: false,
        disabled: None,
        on_paste: Rc::new(RefCell::new(move |text| {
            on_paste(text);
        })),
    }
}

impl PasteButton {
    /// Sets its colors. It is `Secondary` if not set, and one that has nothing behind its words gets that.
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    /// Ignores taps while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }
}

impl From<PasteButton> for Element {
    #[track_caller]
    fn from(paste: PasteButton) -> Self {
        let PasteButton {
            kind,
            is_small,
            disabled,
            on_paste,
        } = paste;
        let is_disabled = Rc::new(move || disabled.as_ref().is_some_and(|disabled| disabled()));
        let drawn = button(words_of_user(TABLE)).kind(kind);
        let drawn = if is_small { drawn.small() } else { drawn };
        let look = {
            let is_disabled = Rc::clone(&is_disabled);
            move || look(kind, is_disabled())
        };
        let pasted = Rc::clone(&on_paste);
        if let Some(control) = paste_control(look, move |text| pasted.borrow_mut()(text)) {
            let room = Element::from(drawn.disabled(true)).opacity(0.0);
            return column()
                .shrink(0.0)
                .child(room.accessibility_hidden())
                .child(control.absolute().inset(0.0));
        }
        let paste = move || {
            if let Some(text) = copied_text() {
                on_paste.borrow_mut()(text);
            }
        };
        drawn.disabled(move || is_disabled()).on_tap(paste).into()
    }
}

fn look(kind: ButtonKind, is_disabled: bool) -> PasteLook {
    let [ground, ink] = kind.colors();
    let is_bare = ground.0[3] == 0;
    PasteLook {
        ink: if is_disabled {
            theme::muted_text()
        } else {
            ink
        },
        ground: if is_disabled || is_bare {
            theme::field()
        } else {
            ground
        },
        radius: theme::radius(),
        is_enabled: !is_disabled,
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, set_test_clipboard, signal};

    use super::*;

    #[test]
    fn a_tap_hands_over_what_was_copied() {
        let (code, is_off) = (signal(String::new()), signal(false));
        let mut app = Headless::new(400.0, 300.0, 1.0, move || {
            let paste = paste_button(move |text| code.set(text));
            column().fill().child(paste.small().disabled(is_off))
        });
        app.tap("Paste");
        assert_eq!(code.get(), "", "nothing was copied yet");
        set_test_clipboard("314159", None);
        is_off.set(true);
        app.tap("Paste");
        assert_eq!(code.get(), "");
        is_off.set(false);
        app.tap("Paste");
        assert_eq!(code.get(), "314159");
    }

    #[test]
    fn a_button_of_the_system_has_words_that_can_be_read() {
        Headless::new(400.0, 300.0, 1.0, || {
            let colors = theme::colors();
            let plain = look(ButtonKind::Plain, false);
            assert_eq!([plain.ground, plain.ink], [colors.field, colors.accent]);
            let main = look(ButtonKind::Primary, false);
            assert_eq!([main.ground, main.ink], [colors.accent, colors.on_accent]);
            let off = look(ButtonKind::Primary, true);
            assert_eq!((off.ground, off.is_enabled), (colors.field, false));
            column()
        });
    }
}
