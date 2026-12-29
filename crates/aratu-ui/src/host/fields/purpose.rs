//! What a field is for, as the app says or as the fields around it show, and the keyboard for that.

use aratu_shell::{Autofill, Capitalize, Keyboard};

use super::field::Field;
use crate::element::fields::TypingSpec;

#[derive(Clone, Copy)]
pub(super) struct Described {
    typing: TypingSpec,
    is_secure: bool,
    is_multiline: bool,
}

impl From<&Field> for Described {
    fn from(field: &Field) -> Self {
        Self {
            typing: field.typing,
            is_secure: field.secure,
            is_multiline: field.multiline,
        }
    }
}

impl Described {
    // One of digits is more often the code of an app than the password of an account.
    fn takes_password(self) -> bool {
        let has_letters = matches!(self.typing.keyboard, None | Some(Keyboard::Text));
        match self.typing.autofill {
            Some(said) => said.is_password(),
            None => self.is_secure && has_letters,
        }
    }

    fn may_be_username(self) -> bool {
        match (self.typing.autofill, self.typing.keyboard) {
            _ if self.is_secure || self.is_multiline => false,
            (Some(said), _) => matches!(said, Autofill::Email | Autofill::Phone),
            (None, None | Some(Keyboard::Text | Keyboard::Email | Keyboard::Phone)) => true,
            (None, Some(_)) => false,
        }
    }

    fn takes_email(self) -> bool {
        self.typing.autofill == Some(Autofill::Email)
            || self.typing.keyboard == Some(Keyboard::Email)
    }

    fn by_itself(self) -> Autofill {
        match (self.typing.autofill, self.typing.keyboard) {
            (Some(said), _) => said,
            (None, Some(Keyboard::Email)) if !self.is_secure => Autofill::Email,
            (None, Some(Keyboard::Phone)) if !self.is_secure => Autofill::Phone,
            (None, _) => Autofill::Off,
        }
    }
}

// Who asks for three has the old one first, and who asks for two has the same one twice.
fn password_at(at: usize, passwords: &[Option<Autofill>]) -> Autofill {
    let said = |wanted: Autofill| move |said: &Option<Autofill>| *said == Some(wanted);
    let is_old = if let Some(new) = passwords.iter().position(said(Autofill::NewPassword)) {
        at < new
    } else if passwords[..at].iter().any(said(Autofill::Password)) {
        false
    } else {
        passwords.len() == 1 || at == 0 && passwords.len() > 2
    };
    if is_old {
        Autofill::Password
    } else {
        Autofill::NewPassword
    }
}

pub(super) fn purposes_on_page(fields: &[Described]) -> Vec<Autofill> {
    let mut found: Vec<_> = fields.iter().map(|field| field.by_itself()).collect();
    let is_password = |at: &usize| fields[*at].takes_password();
    let passwords: Vec<usize> = (0..fields.len()).filter(is_password).collect();
    let said: Vec<_> = passwords
        .iter()
        .map(|at| fields[*at].typing.autofill)
        .collect();
    for (nth, at) in passwords.iter().enumerate() {
        found[*at] = said[nth].unwrap_or_else(|| password_at(nth, &said));
    }
    let before = passwords.first().map_or(&[][..], |first| &fields[..*first]);
    if !found.contains(&Autofill::Username) {
        let may_be = |at: &usize| before[*at].may_be_username();
        let candidates = || (0..before.len()).rev().filter(may_be);
        let with_email = candidates().find(|at| before[*at].takes_email());
        if let Some(at) = with_email.or_else(|| candidates().next()) {
            found[at] = Autofill::Username;
        }
    }
    found
}

pub(super) struct Typing {
    pub(super) keyboard: Keyboard,
    pub(super) capitalize: Capitalize,
    pub(super) autocorrect: bool,
}

pub(super) fn typing_in(field: Described, purpose: Autofill) -> Typing {
    let TypingSpec {
        keyboard,
        capitalize,
        autocorrect,
        ..
    } = field.typing;
    let keyboard = keyboard.unwrap_or(match purpose {
        Autofill::OneTimeCode => Keyboard::Number,
        Autofill::Email => Keyboard::Email,
        Autofill::Phone => Keyboard::Phone,
        _ => Keyboard::Text,
    });
    let is_plain = keyboard == Keyboard::Text && !field.is_secure && purpose == Autofill::Off;
    let usual = match purpose {
        Autofill::Off if is_plain => Capitalize::Sentences,
        Autofill::Name
        | Autofill::GivenName
        | Autofill::FamilyName
        | Autofill::StreetAddress
        | Autofill::City
        | Autofill::Region
        | Autofill::Country => Capitalize::Words,
        Autofill::PostalCode => Capitalize::Characters,
        _ => Capitalize::Never,
    };
    Typing {
        keyboard,
        capitalize: capitalize.unwrap_or(usual),
        autocorrect: autocorrect.unwrap_or(is_plain) && !field.is_secure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Described = Described {
        typing: TypingSpec {
            autofill: None,
            keyboard: None,
            capitalize: None,
            autocorrect: None,
        },
        is_secure: false,
        is_multiline: false,
    };
    const SECRET: Described = Described {
        is_secure: true,
        ..PLAIN
    };

    fn typed_with(keyboard: Keyboard, field: Described) -> Described {
        let typing = TypingSpec {
            keyboard: Some(keyboard),
            ..field.typing
        };
        Described { typing, ..field }
    }

    fn said(autofill: Autofill) -> Described {
        let typing = TypingSpec {
            autofill: Some(autofill),
            ..PLAIN.typing
        };
        let is_secure = autofill.is_password();
        Described {
            typing,
            is_secure,
            ..PLAIN
        }
    }

    #[test]
    fn a_form_to_sign_in_needs_no_word() {
        let email = typed_with(Keyboard::Email, PLAIN);
        for name in [PLAIN, email, typed_with(Keyboard::Phone, PLAIN)] {
            let found = purposes_on_page(&[name, SECRET]);
            assert_eq!(found, [Autofill::Username, Autofill::Password]);
        }
        assert_eq!(
            purposes_on_page(&[SECRET]),
            [Autofill::Password],
            "on a page alone"
        );
    }

    #[test]
    fn a_password_that_is_asked_twice_is_a_new_one() {
        let email = typed_with(Keyboard::Email, PLAIN);
        let found = purposes_on_page(&[PLAIN, email, PLAIN, SECRET, SECRET]);
        let new = Autofill::NewPassword;
        let expected = [Autofill::Off, Autofill::Username, Autofill::Off, new, new];
        assert_eq!(found, expected, "the address counts before what is nearer");
    }

    #[test]
    fn the_old_password_comes_before_the_new_one() {
        let [old, new] = [Autofill::Password, Autofill::NewPassword];
        assert_eq!(purposes_on_page(&[SECRET; 3]), [old, new, new]);
        assert_eq!(purposes_on_page(&[SECRET, said(new)]), [old, new]);
        assert_eq!(purposes_on_page(&[said(old), SECRET]), [old, new]);
        assert_eq!(purposes_on_page(&[said(new), SECRET]), [new, new]);
    }

    #[test]
    fn what_the_app_says_counts() {
        let name = said(Autofill::Name);
        let found = purposes_on_page(&[said(Autofill::Username), PLAIN, name, SECRET]);
        let expected = [
            Autofill::Username,
            Autofill::Off,
            Autofill::Name,
            Autofill::Password,
        ];
        assert_eq!(found, expected);
        let off = Described {
            is_secure: true,
            ..said(Autofill::Off)
        };
        assert_eq!(purposes_on_page(&[PLAIN, off]), [Autofill::Off; 2]);
        let email = said(Autofill::Email);
        assert_eq!(purposes_on_page(&[email, SECRET])[0], Autofill::Username);
    }

    #[test]
    fn what_takes_no_name_is_none() {
        let note = Described {
            is_multiline: true,
            ..PLAIN
        };
        let age = typed_with(Keyboard::Number, PLAIN);
        let off = Autofill::Off;
        assert_eq!(purposes_on_page(&[note, age, SECRET])[..2], [off, off]);
        let code = typed_with(Keyboard::Number, SECRET);
        assert_eq!(
            purposes_on_page(&[PLAIN, code]),
            [off, off],
            "the code of an app"
        );
        assert_eq!(
            purposes_on_page(&[PLAIN, PLAIN]),
            [off, off],
            "with no password"
        );
        assert_eq!(purposes_on_page(&[SECRET, PLAIN])[1], off, "after it");
    }

    #[test]
    fn a_keyboard_shows_whose_address_it_is() {
        let email = typed_with(Keyboard::Email, PLAIN);
        let phone = typed_with(Keyboard::Phone, PLAIN);
        let found = purposes_on_page(&[email, phone]);
        assert_eq!(found, [Autofill::Email, Autofill::Phone]);
    }

    #[test]
    fn the_keyboard_follows_what_a_field_is_for() {
        let of = |purpose| {
            let typing = typing_in(PLAIN, purpose);
            (typing.keyboard, typing.capitalize, typing.autocorrect)
        };
        let [never, words] = [Capitalize::Never, Capitalize::Words];
        assert_eq!(
            of(Autofill::Off),
            (Keyboard::Text, Capitalize::Sentences, true)
        );
        assert_eq!(of(Autofill::Username), (Keyboard::Text, never, false));
        assert_eq!(of(Autofill::OneTimeCode), (Keyboard::Number, never, false));
        assert_eq!(of(Autofill::Email), (Keyboard::Email, never, false));
        assert_eq!(of(Autofill::Phone), (Keyboard::Phone, never, false));
        assert_eq!(of(Autofill::City), (Keyboard::Text, words, false));
        let number = typed_with(Keyboard::Text, said(Autofill::OneTimeCode));
        let asked = typing_in(number, Autofill::OneTimeCode);
        assert_eq!(asked.keyboard, Keyboard::Text, "as the app wants it");
    }
}
