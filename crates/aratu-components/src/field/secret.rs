//! What a field for a password has at its end: an eye that shows it.

use aratu_ui::{
    AppState, Element, Insets, Phrase, Signal, app_state, column, effect, icon, row, signal,
    text_scale,
};

use crate::button::{PRESSED_SHADE, show_press};
use crate::disabled::Disabled;
use crate::icons;
use crate::theme;

const SIDE: f32 = 14.0;
const ICON_SIZE: f32 = 20.0;
const LEAST_BUTTON: f32 = 44.0;

fn button_width() -> f32 {
    LEAST_BUTTON.max(ICON_SIZE * text_scale() + 2.0 * SIDE)
}

pub(super) fn around(
    input: Element,
    is_shown: Signal<bool>,
    padding: Insets,
    disabled: &Disabled,
) -> Element {
    hide_as_the_app_leaves(is_shown);
    let padding = move || Insets {
        right: button_width(),
        ..padding
    };
    let eye = disabled.keep_fingers_out(disabled.tell(eye(is_shown, disabled)));
    column()
        .shrink(0.0)
        .child(input.padding_edges(padding))
        .child(eye.absolute().right(0.0).top(0.0).bottom(0.0))
}

// The system keeps a picture of the app, to show among the others.
fn hide_as_the_app_leaves(is_shown: Signal<bool>) {
    effect(move || {
        if app_state() != AppState::Active {
            is_shown.set(false);
        }
    });
}

fn eye(is_shown: Signal<bool>, disabled: &Disabled) -> Element {
    let press = signal(0.0);
    let drawn = icon(move || {
        if is_shown.get() {
            icons::EYE_OFF
        } else {
            icons::EYE
        }
    });
    let drawn = drawn
        .font_size(ICON_SIZE)
        .color(move || theme::muted_text().mix(theme::text(), press.get() * PRESSED_SHADE));
    row()
        .width(button_width)
        .center()
        .on_press(move |is_down| show_press(press, is_down))
        .on_tap(move || is_shown.update(|is_shown| *is_shown = !*is_shown))
        .accessibility_label(|| Phrase::ShowPassword.text())
        .accessibility_checked(is_shown)
        .child(disabled.fade(drawn))
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Access, Autofill, Headless, Key, Modifiers, safe_area};

    use super::*;
    use crate::text_field;

    const DOTS: &str = "\u{2022}\u{2022}\u{2022}";

    fn sign_in(password: Signal<String>, is_disabled: Signal<bool>) -> Headless {
        Headless::new(400.0, 300.0, 1.0, move || {
            let field = text_field(password).label("Password").secure();
            column()
                .fill()
                .padding_edges(safe_area)
                .child(field.disabled(is_disabled))
        })
    }

    fn told(app: &Headless, label: &str) -> Access {
        app.find(label).expect("it is there")
    }

    #[test]
    fn an_eye_shows_the_password_and_hides_it_again() {
        let mut app = sign_in(signal("abc".into()), signal(false));
        assert_eq!(told(&app, "Password").value, DOTS);
        assert_eq!(told(&app, "Show password").state.checked, Some(false));
        app.tap("Show password");
        assert_eq!(told(&app, "Password").value, "abc");
        assert_eq!(told(&app, "Show password").state.checked, Some(true));
        app.tap("Show password");
        assert_eq!(told(&app, "Password").value, DOTS);
    }

    #[test]
    fn a_field_for_a_new_password_has_an_eye_too() {
        let password = signal("abc".to_owned());
        let mut app = Headless::new(400.0, 300.0, 1.0, move || {
            let field = text_field(password).autofill(Autofill::NewPassword);
            column().fill().child(field.label("Password"))
        });
        assert_eq!(told(&app, "Password").value, DOTS);
        app.tap("Show password");
        assert_eq!(told(&app, "Password").value, "abc");
    }

    #[test]
    fn who_writes_goes_on_where_they_were() {
        let password = signal(String::new());
        let mut app = sign_in(password, signal(false));
        app.tap("Password");
        app.type_text("cab");
        app.press_key(Key::Left, Modifiers::default());
        app.tap("Show password");
        assert!(app.is_keyboard_shown());
        app.type_text("r");
        assert_eq!(password.get(), "carb");
    }

    #[test]
    fn it_is_hidden_as_the_app_leaves() {
        let mut app = sign_in(signal("abc".into()), signal(false));
        app.tap("Show password");
        app.set_app_state(AppState::Inactive);
        assert_eq!(told(&app, "Password").value, DOTS);
        app.set_app_state(AppState::Active);
        assert_eq!(told(&app, "Password").value, DOTS);
    }

    #[test]
    fn an_eye_is_large_enough_for_a_finger_and_off_with_its_field() {
        let is_disabled = signal(false);
        let mut app = sign_in(signal("abc".into()), is_disabled);
        let [x, _, width, height] = told(&app, "Show password").frame;
        assert!(width >= 44.0 && height >= 44.0 && x + width == 400.0);
        is_disabled.set(true);
        app.settle();
        let eye = told(&app, "Show password");
        assert!(eye.state.disabled);
        app.tap_at(x + width / 2.0, eye.frame[1] + height / 2.0);
        assert_eq!(told(&app, "Password").value, DOTS);
    }
}
