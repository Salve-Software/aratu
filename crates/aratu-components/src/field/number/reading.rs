//! What somebody types for a number: digits of any language, with the signs between them.

use crate::stepper::number::Number;

const LAST_GROUP: usize = 3;
const ZEROS_OF_SCRIPTS: [char; 18] = [
    '0', '\u{660}', '\u{6f0}', '\u{966}', '\u{9e6}', '\u{a66}', '\u{ae6}', '\u{b66}', '\u{be6}',
    '\u{c66}', '\u{ce6}', '\u{d66}', '\u{e50}', '\u{ed0}', '\u{f20}', '\u{1040}', '\u{17e0}',
    '\u{ff10}',
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reading<T> {
    Nothing,
    Number(T),
    Unfinished { is_negative: bool },
    Beyond,
    NotWhole,
    NoNumber,
}

struct Typed {
    minus: Option<bool>,
    digits: String,
}

struct Split<'a> {
    whole: String,
    decimals: &'a str,
    decimal_sign: Option<char>,
}

pub(super) fn read<T: Number>(text: &str, decimal_sign: char) -> Reading<T> {
    let Some(Typed { minus, digits }) = typed(text, decimal_sign) else {
        return Reading::NoNumber;
    };
    let is_negative = minus == Some(true);
    if !digits.contains(|letter: char| letter.is_ascii_digit()) {
        return if digits.is_empty() && minus.is_none() {
            Reading::Nothing
        } else {
            Reading::Unfinished { is_negative }
        };
    }
    let Some(split) = split(&digits, decimal_sign) else {
        return Reading::NoNumber;
    };
    let Split {
        whole, decimals, ..
    } = split;
    let has_part = decimals.contains(|digit| digit != '0');
    if T::IS_WHOLE && has_part {
        let has_own_sign = split.decimal_sign == Some(decimal_sign);
        let may_be_a_group = !has_own_sign && decimals.len() < LAST_GROUP;
        return if may_be_a_group {
            Reading::Unfinished { is_negative }
        } else {
            Reading::NotWhole
        };
    }
    let is_zero = !has_part && whole.bytes().all(|digit| digit == b'0');
    let minus = if is_negative && !is_zero { "-" } else { "" };
    let plain = if has_part {
        format!("{minus}0{whole}.{decimals}")
    } else {
        format!("{minus}0{whole}")
    };
    T::read(&plain).map_or(Reading::Beyond, Reading::Number)
}

fn typed(text: &str, decimal_sign: char) -> Option<Typed> {
    let (mut minus, mut digits) = (None, String::new());
    for letter in text.chars().filter(|letter| !is_passed_over(*letter)) {
        match letter {
            '-' | '\u{2212}' | '\u{2013}' | '+' if minus.is_none() && digits.is_empty() => {
                minus = Some(letter != '+');
            }
            '.' | ',' => digits.push(letter),
            '\u{ff0e}' => digits.push('.'),
            '\u{ff0c}' | '\u{60c}' => digits.push(','),
            '\u{66b}' => digits.push(decimal_sign),
            _ => digits.push(digit(letter)?),
        }
    }
    Some(Typed { minus, digits })
}

// Groups are apart by spaces and apostrophes too, and the marks tell which way a line runs.
fn is_passed_over(letter: char) -> bool {
    let between = ['\'', '\u{2019}', '\u{66c}'];
    let marks = ['\u{200e}', '\u{200f}', '\u{61c}'];
    letter.is_whitespace() || between.contains(&letter) || marks.contains(&letter)
}

pub(crate) fn digit(letter: char) -> Option<char> {
    let mut values =
        (ZEROS_OF_SCRIPTS.iter()).map(|zero| u32::from(letter).wrapping_sub(u32::from(*zero)));
    let value = values.find(|value| *value < 10)?;
    char::from_digit(value, 10)
}

fn split(digits: &str, decimal_sign: char) -> Option<Split<'_>> {
    let sign = sign_of_decimals(digits, decimal_sign);
    let (whole, decimals) = match sign {
        Some(sign) => digits.rsplit_once(sign)?,
        None => (digits, ""),
    };
    Some(Split {
        whole: without_groups(whole)?,
        decimals,
        decimal_sign: sign,
    })
}

// A sign that comes once is the decimal one, unless this language has the other one and a group follows. Of
// two kinds it is the last.
fn sign_of_decimals(digits: &str, decimal_sign: char) -> Option<char> {
    let (before, last) = digits
        .char_indices()
        .rfind(|(_, letter)| is_sign(*letter))?;
    let after = digits.len() - before - 1;
    let mut others = digits[..before].chars().filter(|letter| is_sign(*letter));
    let Some(other) = others.next() else {
        let is_first_group = (1..=LAST_GROUP).contains(&before) && !digits.starts_with('0');
        let is_group = last != decimal_sign && after == LAST_GROUP && is_first_group;
        return (!is_group).then_some(last);
    };
    let is_other_kind = other != last;
    is_other_kind.then_some(last)
}

fn is_sign(letter: char) -> bool {
    matches!(letter, '.' | ',')
}

fn without_groups(whole: &str) -> Option<String> {
    let Some(sign) = whole.chars().find(|letter| is_sign(*letter)) else {
        return Some(whole.to_owned());
    };
    let groups: Vec<&str> = whole.split(sign).collect();
    let [first, between @ .., last] = &groups[..] else {
        return None;
    };
    let are_as_long = (1..=LAST_GROUP).contains(&first.len())
        && last.len() == LAST_GROUP
        && between.iter().all(|group| matches!(group.len(), 2 | 3));
    let whole = groups.concat();
    (are_as_long && !whole.contains(is_sign)).then_some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads<T: Number + std::fmt::Debug>(sign: char, expected: &[(&str, Reading<T>)]) {
        for (text, reading) in expected {
            assert_eq!(read::<T>(text, sign), *reading, "{text:?} with {sign:?}");
        }
    }

    #[test]
    fn what_is_typed_on_the_way_to_a_number_is_one_or_may_become_one() {
        let begun = Reading::Unfinished { is_negative: false };
        let below = Reading::Unfinished { is_negative: true };
        reads(
            '.',
            &[
                ("", Reading::Nothing),
                ("  ", Reading::Nothing),
                ("1", Reading::Number(1.0)),
                ("1.", Reading::Number(1.0)),
                ("1.0", Reading::Number(1.0)),
                ("1.05", Reading::Number(1.05)),
                (".", begun),
                (".5", Reading::Number(0.5)),
                ("+", begun),
                ("-", below),
                ("-.", below),
                ("-0", Reading::Number(0.0)),
                ("-0.5", Reading::Number(-0.5)),
            ],
        );
    }

    #[test]
    fn a_comma_and_a_point_are_read_as_the_user_writes_them() {
        let same = [("1,5", 1.5), ("1.5", 1.5), ("0,250", 0.25), ("0.250", 0.25)];
        for (text, number) in same {
            reads('.', &[(text, Reading::Number(number))]);
            reads(',', &[(text, Reading::Number(number))]);
        }
        let both = [
            ("1,234.5", 1234.5),
            ("1.234,5", 1234.5),
            ("1.234.567", 1_234_567.0),
        ];
        for (text, number) in both {
            reads('.', &[(text, Reading::Number(number))]);
            reads(',', &[(text, Reading::Number(number))]);
        }
        reads(
            '.',
            &[
                ("1,234", Reading::Number(1_234.0)),
                ("1.234", Reading::Number(1.234)),
            ],
        );
        reads(
            ',',
            &[
                ("1.234", Reading::Number(1_234.0)),
                ("1,234", Reading::Number(1.234)),
            ],
        );
        reads('.', &[("12,34,567.8", Reading::Number(1_234_567.8))]);
        reads(',', &[("1 234 567,8", Reading::Number(1_234_567.8))]);
        reads('.', &[("1\u{2019}234.5", Reading::Number(1_234.5))]);
    }

    #[test]
    fn digits_of_other_languages_are_read_too() {
        reads(
            '.',
            &[
                ("١٬٢٣٤٫٥", Reading::Number(1_234.5)),
                ("۷۸", Reading::Number(78.0)),
            ],
        );
        reads(
            '.',
            &[
                ("१२", Reading::Number(12)),
                ("\u{61c}-٧", Reading::Number(-7)),
            ],
        );
        reads('.', &[("１２．５", Reading::Number(12.5))]);
    }

    #[test]
    fn a_whole_number_has_no_part() {
        reads(
            '.',
            &[
                ("12.", Reading::Number(12_u8)),
                ("12.00", Reading::Number(12)),
                ("012", Reading::Number(12)),
                ("-0", Reading::Number(0)),
                ("12.5", Reading::NotWhole),
                (".5", Reading::NotWhole),
                ("256", Reading::Beyond),
                ("-1", Reading::Beyond),
            ],
        );
        let begun = Reading::Unfinished { is_negative: false };
        reads(
            '.',
            &[
                ("1,", Reading::Number(1)),
                ("1,2", begun),
                ("1,234", Reading::Number(1_234)),
            ],
        );
        reads('.', &[("99999999999999999999", Reading::<i64>::Beyond)]);
    }

    #[test]
    fn what_is_no_number_is_told_from_one() {
        for text in [
            "a",
            "12a",
            "5 kg",
            "1-2",
            "--1",
            "1.2.3",
            "12.10.2026",
            "1,2.5,6",
            "1,,2",
            "10%",
        ] {
            reads(',', &[(text, Reading::<f64>::NoNumber)]);
            reads('.', &[(text, Reading::<f64>::NoNumber)]);
        }
    }

    #[test]
    fn no_text_ends_the_app() {
        let letters = [
            '-', '+', '.', ',', ' ', '0', '1', '9', '٣', '\'', 'e', '٫', '−',
        ];
        for seed in 0..40_000_u32 {
            let mut left = seed;
            let mut text = String::new();
            while left > 0 {
                text.push(letters[left as usize % letters.len()]);
                left /= letters.len() as u32;
            }
            for sign in ['.', ','] {
                read::<u32>(&text, sign);
                if let Reading::Number(number) = read::<f64>(&text, sign) {
                    assert!(number.is_finite(), "{text:?}");
                }
            }
        }
    }
}
