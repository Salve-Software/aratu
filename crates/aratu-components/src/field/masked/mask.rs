//! What a mask makes of a text: the letters that were typed, and how they are shown.

use std::ops::Range;

use super::country::without_country_code;
use crate::field::number::reading::digit;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign {
    Digit,
    Letter,
    Either,
    Fixed(char),
}

pub(super) struct Mask(Vec<Pattern>);

#[derive(Default)]
struct Pattern(Vec<Sign>);

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Typed {
    pub(super) letters: String,
    pub(super) before_caret: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shown {
    pub(super) text: String,
    pub(super) caret: usize,
}

impl Sign {
    fn taken(self, letter: char) -> Option<char> {
        let as_letter = || {
            let is_letter = letter.is_ascii_alphabetic();
            is_letter.then(|| letter.to_ascii_uppercase())
        };
        match self {
            Self::Digit => digit(letter),
            Self::Letter => as_letter(),
            Self::Either => digit(letter).or_else(as_letter),
            Self::Fixed(_) => None,
        }
    }

    fn is_place(self) -> bool {
        !matches!(self, Self::Fixed(_))
    }
}

impl Pattern {
    fn places(&self) -> impl Iterator<Item = Sign> {
        self.0.iter().copied().filter(|sign| sign.is_place())
    }

    fn letters_in(&self, shown: &str) -> impl Iterator<Item = (usize, char)> {
        let signs = self.0.iter().zip(shown.char_indices());
        signs
            .filter(|(sign, _)| sign.is_place())
            .map(|(_, letter)| letter)
    }

    fn fill(&self, parts: [&str; 2]) -> (Typed, usize) {
        let mut places = self.places().peekable();
        let (mut typed, mut left_out) = (Typed::default(), 0);
        for (part, is_before) in parts.iter().zip([true, false]) {
            for letter in part.chars() {
                if let Some(taken) = places.peek().and_then(|place| place.taken(letter)) {
                    typed.letters.push(taken);
                    places.next();
                } else {
                    left_out += 1;
                }
            }
            if is_before {
                typed.before_caret = typed.letters.len();
            }
        }
        (typed, left_out)
    }
}

impl Mask {
    pub(super) fn of(mask: &str) -> Self {
        let (mut patterns, mut pattern) = (Vec::new(), Pattern::default());
        let mut signs = mask.chars();
        while let Some(sign) = signs.next() {
            pattern.0.push(match sign {
                '#' => Sign::Digit,
                'A' => Sign::Letter,
                '*' => Sign::Either,
                '\\' => Sign::Fixed(signs.next().unwrap_or(sign)),
                '|' => {
                    patterns.push(std::mem::take(&mut pattern));
                    continue;
                }
                sign => Sign::Fixed(sign),
            });
        }
        patterns.push(pattern);
        Self(patterns)
    }

    fn places(&self) -> impl Iterator<Item = Sign> {
        self.0.iter().flat_map(Pattern::places)
    }

    fn takes(&self, letter: char) -> bool {
        self.places().any(|place| place.taken(letter).is_some())
    }

    pub(super) fn has_letters(&self) -> bool {
        self.places().any(|place| place != Sign::Digit)
    }

    fn pattern_for(&self, letters: &str) -> &Pattern {
        let has_all = |pattern: &&Pattern| pattern.fill([letters, ""]).1 == 0;
        let last = self.0.last().expect("a mask has a pattern");
        self.0.iter().find(has_all).unwrap_or(last)
    }

    fn fill(&self, parts: [&str; 2]) -> Typed {
        let filled = self.0.iter().map(|pattern| pattern.fill(parts));
        let best = filled.min_by_key(|(_, left_out)| *left_out);
        best.map(|(typed, _)| typed).unwrap_or_default()
    }

    pub(super) fn show(&self, typed: &Typed) -> Shown {
        let (mut letters, mut text) = (typed.letters.chars().peekable(), String::new());
        let pattern = self.pattern_for(&typed.letters);
        for sign in &pattern.0 {
            if letters.peek().is_none() {
                break;
            }
            match sign {
                Sign::Fixed(sign) => text.push(*sign),
                _ => text.extend(letters.next()),
            }
        }
        let before = pattern.letters_in(&text).take(typed.before_caret);
        let caret = before
            .last()
            .map_or(0, |(at, letter)| at + letter.len_utf8());
        Shown { text, caret }
    }

    // For a text that comes as a whole. If it still has too many letters without the code of a country, the
    // last ones count.
    pub(super) fn read(&self, text: &str) -> Typed {
        let letters_of = |text: &str| -> String {
            let letters = text.chars().filter(|letter| self.takes(*letter));
            letters.collect()
        };
        let places = self.0.iter().map(|pattern| pattern.places().count());
        let most = places.max().unwrap_or_default();
        let mut letters = letters_of(text);
        if letters.chars().count() > most {
            letters = without_country_code(text).map_or(letters, letters_of);
        }
        let too_many = letters.chars().count().saturating_sub(most);
        let start = letters.char_indices().nth(too_many);
        let start = start.map_or(letters.len(), |(at, _)| at);
        self.fill([&letters[start..], ""])
    }

    pub(super) fn edit(&self, typed: &Typed, was: &Shown, now: &Shown) -> Typed {
        let (mut gone, mut new) = change(&was.text, now);
        if !new.is_empty() && !new.chars().any(|letter| self.takes(letter)) {
            (gone, new) = (was.caret..was.caret, "");
        }
        let mut parts = [String::new(), String::new()];
        let mut is_letter_gone = false;
        let pattern = self.pattern_for(&typed.letters);
        for (at, letter) in pattern.letters_in(&was.text) {
            if gone.contains(&at) {
                is_letter_gone = true;
            } else {
                parts[usize::from(at >= gone.end)].push(letter);
            }
        }
        if parts.iter().all(String::is_empty) {
            return self.read(new);
        }
        let [before, after] = &mut parts;
        if new.is_empty() && !gone.is_empty() && !is_letter_gone {
            if was.caret > gone.start {
                before.pop();
            } else {
                after.drain(..after.len().min(1));
            }
        }
        before.push_str(new);
        self.fill([before, after])
    }
}

// What is gone from a text, and what came in its place: up to the caret, where several would do.
fn change<'a>(was: &str, now: &'a Shown) -> (Range<usize>, &'a str) {
    let is_alike = |(one, other): &(char, char)| one == other;
    let length = |letters: usize, (one, _): (char, char)| letters + one.len_utf8();
    let after = &now.text[now.text.floor_char_boundary(now.caret)..];
    let behind = was.chars().rev().zip(after.chars().rev());
    let behind = behind.take_while(is_alike).fold(0, length);
    let (rest, new) = (
        &was[..was.len() - behind],
        &now.text[..now.text.len() - behind],
    );
    let ahead = rest.chars().zip(new.chars());
    let ahead = ahead.take_while(is_alike).fold(0, length);
    (ahead..rest.len(), &new[ahead..])
}
