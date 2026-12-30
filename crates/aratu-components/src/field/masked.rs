//! A field for what is written with signs that nobody types, such as a phone number.

mod country;
mod mask;

use aratu_ui::{Capitalize, Keyboard, Selection, Signal, batch, effect, signal, text_input};

use super::TextField;
use mask::{Mask, Shown, Typed};

/// A field that puts signs between what is typed, as `(##) #####-####`: `#` is a digit, `A` a letter, which
/// becomes a capital, `*` one of both, and `|` leads on to a longer mask. Its signal has only what was typed.
#[track_caller]
pub fn masked_field(value: Signal<String>, mask: &str) -> TextField {
    let (shown, mask) = (signal(String::new()), Mask::of(mask));
    let has_letters = mask.has_letters();
    let field = TextField {
        follow_mask: Some(Box::new(move |selection| {
            follow(value, shown, selection, mask);
        })),
        ..TextField::around(text_input(shown), value)
    };
    if has_letters {
        field.autocorrect(false).capitalize(Capitalize::Characters)
    } else {
        field.keyboard(Keyboard::Number)
    }
}

/// Puts the signs of a mask between the letters of a text, as `masked_field` shows them: `masked("01310100",
/// "#####-###")` is "01310-100".
pub fn masked(text: &str, mask: &str) -> String {
    let mask = Mask::of(mask);
    mask.show(&mask.read(text)).text
}

fn follow(value: Signal<String>, text: Signal<String>, selection: Signal<Selection>, mask: Mask) {
    let (mut typed, mut shown) = (Typed::default(), Shown::default());
    effect(move || {
        let (letters, caret) = (value.get(), selection.get().caret);
        let now = Shown {
            text: text.get(),
            caret,
        };
        if now.text != shown.text {
            typed = mask.edit(&typed, &shown, &now);
        } else if letters != typed.letters {
            typed = mask.read(&letters);
        } else {
            shown.caret = caret;
            return;
        }
        shown = mask.show(&typed);
        batch(|| {
            value.set(typed.letters.clone());
            text.set(shown.text.clone());
            selection.set(Selection {
                anchor: shown.caret,
                caret: shown.caret,
                ..Selection::default()
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use aratu_ui::{Autofill, Headless, Key, Modifiers, column};

    use super::*;
    use crate::{button, form};

    const PHONE: &str = "(##) #####-####";
    const ANY_PHONE: &str = "(##) ####-####|(##) #####-####";
    const NONE: Modifiers = Modifiers {
        shift: false,
        alt: false,
        command: false,
    };

    fn open(value: Signal<String>, mask: &'static str) -> Headless {
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let field = masked_field(value, mask).label("Number");
            column().fill().child(field.autofill(Autofill::Phone))
        });
        app.tap("Number");
        app
    }

    fn shown(app: &Headless) -> String {
        app.find("Number").expect("the field").value
    }

    fn type_letters(app: &mut Headless, letters: &str) -> Vec<String> {
        let typed = letters.chars().map(|letter| {
            app.type_text(&letter.to_string());
            shown(app)
        });
        typed.collect()
    }

    #[test]
    fn signs_come_with_the_digit_after_them() {
        let phone = signal(String::new());
        let mut app = open(phone, PHONE);
        let typed = type_letters(&mut app, "1198x7");
        assert_eq!(
            typed,
            ["(1", "(11", "(11) 9", "(11) 98", "(11) 98", "(11) 987"]
        );
        type_letters(&mut app, "6543219");
        assert_eq!(shown(&app), "(11) 98765-4321", "and none is too many");
        assert_eq!(phone.get(), "11987654321");
    }

    #[test]
    fn delete_goes_over_signs_and_the_caret_stays_behind_its_digit() {
        let phone = signal("11987654321".to_owned());
        let mut app = open(phone, PHONE);
        let left = |app: &mut Headless, times: usize| {
            for _ in 0..times {
                app.press_key(Key::Left, NONE);
            }
        };
        left(&mut app, "98765-4321".len());
        app.press_key(Key::Backspace, NONE);
        assert_eq!(
            (shown(&app).as_str(), phone.get().as_str()),
            ("(19) 87654-321", "1987654321")
        );
        type_letters(&mut app, "20");
        assert_eq!(shown(&app), "(12) 09876-5432");
        app.press_key(Key::Delete, NONE);
        assert_eq!(phone.get(), "1208765432");
        app.press_key(Key::Home, NONE);
        type_letters(&mut app, "5");
        assert_eq!(phone.get(), "51208765432");
    }

    fn with_signs(digits: &str, mask: &str) -> String {
        let mut masks = mask.split('|');
        let mask = masks.find(|mask| mask.matches('#').count() >= digits.len());
        let (mut digits, mut text) = (digits.chars().peekable(), String::new());
        for sign in mask.expect("a mask with room").chars() {
            match digits.peek() {
                None => break,
                Some(_) if sign != '#' => text.push(sign),
                Some(_) => text.extend(digits.next()),
            }
        }
        text
    }

    #[test]
    fn edits_do_to_the_digits_what_they_do_to_a_text_with_no_signs() {
        for mask in [PHONE, ANY_PHONE] {
            edit_at_random(mask);
        }
    }

    fn edit_at_random(mask: &'static str) {
        let (phone, selection) = (signal(String::new()), signal(Selection::default()));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let field = masked_field(phone, mask).label("Number");
            column().fill().child(field.selection(selection))
        });
        app.tap("Number");
        let (mut digits, mut seed) = (String::new(), 7_u32);
        let mut roll = |sides: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % sides
        };
        for step in 0..4_000 {
            let text = shown(&app);
            let Selection { anchor, caret, .. } = selection.get();
            let before = |at: usize| {
                text[..at]
                    .matches(|sign: char| sign.is_ascii_digit())
                    .count()
            };
            let [from, to] = [anchor.min(caret), anchor.max(caret)].map(before);
            let has_only_signs = from == to && anchor != caret;
            let what = roll(12);
            let mut expected = None;
            match what {
                0..4 => {
                    let new: String = (0..=roll(3))
                        .map(|_| char::from(b'0' + roll(10) as u8))
                        .collect();
                    app.type_text(&new);
                    digits.replace_range(from..to, &new);
                    digits.truncate(11);
                    expected = Some((from + new.len()).min(11));
                }
                4 => app.type_text("x"),
                5..7 => {
                    let is_backspace = what == 5;
                    app.press_key(
                        if is_backspace {
                            Key::Backspace
                        } else {
                            Key::Delete
                        },
                        NONE,
                    );
                    let goes_back = if has_only_signs {
                        caret > anchor
                    } else {
                        is_backspace
                    };
                    let gone = match (from == to, goes_back) {
                        (false, _) => from..to,
                        (true, true) => from.saturating_sub(1)..from,
                        (true, false) => from..digits.len().min(from + 1),
                    };
                    expected = Some(gone.start);
                    digits.replace_range(gone, "");
                }
                7 => {
                    digits = (0..roll(12))
                        .map(|_| char::from(b'0' + roll(10) as u8))
                        .collect();
                    phone.set(digits.clone());
                    app.settle();
                }
                8 => {
                    let (shift, command) = (roll(3) == 0, true);
                    let keys = Modifiers {
                        shift,
                        command,
                        ..NONE
                    };
                    app.press_key(Key::Character('z'), keys);
                    digits = phone.get();
                }
                _ => {
                    let key = [Key::Left, Key::Right, Key::Home, Key::End][roll(4) as usize];
                    let shift = roll(2) == 0;
                    app.press_key(key, Modifiers { shift, ..NONE });
                }
            }
            let told = format!("step {step}: {what} at {anchor} to {caret} of {text:?}");
            assert_eq!(phone.get(), digits, "{told}");
            assert_eq!(shown(&app), with_signs(&digits, mask), "{told}");
            assert_eq!(masked(&digits, mask), with_signs(&digits, mask), "{told}");
            if let Some(expected) = expected {
                let text = shown(&app);
                let caret = selection.get().caret;
                let before = text[..caret]
                    .matches(|sign: char| sign.is_ascii_digit())
                    .count();
                assert_eq!(before, expected, "{told}");
            }
        }
    }

    #[test]
    fn a_number_that_comes_whole_leaves_out_the_country() {
        let phone = signal(String::new());
        let mut app = open(phone, PHONE);
        for number in ["+55 11 98765-4321", "(11) 98765 4321", "5511987654321"] {
            app.autofill(&[(Autofill::Phone, number)]);
            assert_eq!(shown(&app), "(11) 98765-4321", "{number}");
        }
        phone.set("21 3333".to_owned());
        app.settle();
        assert_eq!(
            (shown(&app).as_str(), phone.get()),
            ("(21) 3333", "213333".into())
        );
    }

    #[test]
    fn a_mask_may_have_digits_of_its_own_and_letters() {
        let phone = signal(String::new());
        let mut app = open(phone, "+55 (##) #####-####");
        type_letters(&mut app, "5599");
        assert_eq!(
            (shown(&app).as_str(), phone.get().as_str()),
            ("+55 (55) 99", "5599")
        );
        drop(app);
        let company = signal(String::new());
        let mut app = open(company, r"**.***.***/****-##\A");
        type_letters(&mut app, "12abc34501de35");
        assert_eq!(shown(&app), "12.ABC.345/01DE-35");
        assert_eq!(company.get(), "12ABC34501DE35");
    }

    #[test]
    fn a_step_back_goes_as_far_as_the_last_sign() {
        let phone = signal(String::new());
        let mut app = open(phone, PHONE);
        type_letters(&mut app, "1198765");
        let command = Modifiers {
            command: true,
            ..NONE
        };
        app.press_key(Key::Character('z'), command);
        assert_eq!((shown(&app), phone.get()), ("(11) 9".into(), "119".into()));
    }

    #[test]
    fn what_has_no_room_in_one_mask_goes_on_in_the_next() {
        let whose = signal(String::new());
        let mut app = open(whose, "###.###.###-##|**.***.***/****-##");
        type_letters(&mut app, "52998224725");
        assert_eq!(shown(&app), "529.982.247-25");
        type_letters(&mut app, "1");
        assert_eq!(shown(&app), "52.998.224/7251");
        app.press_key(Key::Backspace, NONE);
        assert_eq!(shown(&app), "529.982.247-25");
        whose.set("12abc34501de35".to_owned());
        app.settle();
        assert_eq!(shown(&app), "12.ABC.345/01DE-35");

        let phone = signal(String::new());
        let mut app = open(phone, ANY_PHONE);
        for (number, wanted) in [
            ("+55 11 3333-4444", "(11) 3333-4444"),
            ("+551133334444", "(11) 3333-4444"),
            ("+55 11 98765-4321", "(11) 98765-4321"),
            ("5511987654321", "(11) 98765-4321"),
        ] {
            app.autofill(&[(Autofill::Phone, number)]);
            assert_eq!(shown(&app), wanted, "{number}");
        }
    }

    #[test]
    fn a_form_looks_at_what_was_typed() {
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let form = form();
            let is_short = |cep: &str| (cep.len() < 8).then(|| format!("{} of 8", cep.len()));
            let field = masked_field(signal(String::new()), "#####-###").label("Number");
            let send = button("Send").on_tap(move || form.check());
            column()
                .fill()
                .child(field.check(form, is_short))
                .child(send)
        });
        app.tap("Number");
        type_letters(&mut app, "013101");
        app.tap("Send");
        app.settle();
        assert!(app.read().iter().any(|text| text.contains("6 of 8")));
    }

    #[test]
    fn a_text_is_shown_elsewhere_as_in_the_field() {
        assert_eq!(masked("01310100", "#####-###"), "01310-100");
        assert_eq!(masked("abc1d23", "AAA-#*##"), "ABC-1D23");
        assert_eq!(masked("", "#####-###"), "");
    }

    #[test]
    fn who_hears_of_the_text_gets_what_was_typed() {
        let told = Rc::new(RefCell::new(Vec::new()));
        let (submitted, left) = (Rc::clone(&told), Rc::clone(&told));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let field = masked_field(signal(String::new()), "##/##").label("Number");
            let field = field.on_submit(move |day| submitted.borrow_mut().push(day.to_owned()));
            column()
                .fill()
                .child(field.on_blur(move |day| left.borrow_mut().push(day.to_owned())))
        });
        app.tap("Number");
        type_letters(&mut app, "2912");
        app.press_key(Key::Enter, NONE);
        app.press_key(Key::Escape, NONE);
        app.settle();
        assert_eq!(*told.borrow(), ["2912", "2912"]);
    }
}
