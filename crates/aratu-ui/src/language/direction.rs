//! Which languages and letters run from right to left.

use super::Tag;

const LANGUAGES: [&str; 23] = [
    "ar", "arc", "ars", "azb", "ckb", "dv", "fa", "glk", "he", "khw", "ks", "lrc", "mzn", "nqo",
    "pnb", "prs", "ps", "sd", "sdh", "skr", "ug", "ur", "yi",
];
const SCRIPTS: [&str; 8] = [
    "Adlm", "Arab", "Hebr", "Mand", "Nkoo", "Rohg", "Syrc", "Thaa",
];

pub(crate) fn is_right_to_left(tag: &str) -> bool {
    match Tag::of(tag) {
        Tag {
            script: "",
            language,
            ..
        } => LANGUAGES.contains(&language),
        Tag { script, .. } => SCRIPTS.contains(&script),
    }
}

fn is_from_right(letter: char) -> bool {
    matches!(
        letter,
        '\u{5be}'..='\u{8ff}'
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{feff}'
            | '\u{10800}'..='\u{10fff}'
            | '\u{1e800}'..='\u{1efff}'
    )
}

// Whether a value would fall apart in a text that runs the other way, as a name or the groups of a
// telephone number do.
pub(super) fn runs_against(value: &str, is_rtl: bool) -> bool {
    let has_letter = |from_right: bool| {
        let mut letters = value.chars().filter(|letter| letter.is_alphabetic());
        letters.any(|letter| is_from_right(letter) == from_right)
    };
    if !is_rtl {
        return !value.is_ascii() && has_letter(true);
    }
    let has_groups = || {
        let has_digits = value.contains(|letter: char| letter.is_ascii_digit());
        has_digits && value.contains(['+', ' ', '-', '('])
    };
    has_letter(false) || has_groups() && !has_letter(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_runs_as_its_letters_do() {
        for tag in [
            "ar", "ar-EG", "he-IL", "iw", "fa-IR", "ur-PK", "pa-PK", "uz-Arab", "yi",
        ] {
            assert!(is_right_to_left(tag), "{tag}");
        }
        for tag in [
            "en", "pt-BR", "pa", "ks-Deva", "az", "zh-Hant", "ku", "", "a",
        ] {
            assert!(!is_right_to_left(tag), "{tag}");
        }
    }

    #[test]
    fn a_value_is_set_apart_only_if_it_runs_the_other_way() {
        let in_english =
            ["Ana", "3", "+55 11 9999-0000", "é", ""].map(|value| runs_against(value, false));
        assert_eq!(in_english, [false; 5]);
        assert!(runs_against("دانا", false) && runs_against("דנה 2", false));
        for value in ["Ana", "C++", "+55 11 9999-0000", "2026-01-15"] {
            assert!(runs_against(value, true), "{value}");
        }
        for value in ["3", "٣", "1.5", "10:30", "دانا", "15 يناير", ""] {
            assert!(!runs_against(value, true), "{value}");
        }
    }
}
