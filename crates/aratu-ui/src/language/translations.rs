//! The words of an app as `words!` keeps them: for each language one text, with all that it says.

use super::direction::runs_against;
use super::{Languages, plurals, shown_among};
use crate::Words;
use crate::written::numbers::write_count;

const FIRST_VALUE: char = '\u{1}';
const LAST_VALUE: char = '\u{8}';
const ROOM_FOR_VALUES: usize = 16;
// Around a value whose letters run the other way than those of the text.
const ISOLATE: char = '\u{2068}';
const END_OF_ISOLATE: char = '\u{2069}';

/// What `words!` makes of the words in it.
#[doc(hidden)]
#[derive(Debug)]
pub struct Translations {
    pub languages: Languages,
    pub texts: &'static [Translation],
}

/// All that is said in one language, and where each text starts.
#[doc(hidden)]
#[derive(Debug)]
pub struct Translation {
    pub letters: &'static str,
    pub starts: &'static [u32],
    pub plural: fn(u64) -> usize,
}

/// A whole number of any type: how many there are of something.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a whole number, and only whole numbers are counted",
    label = "this takes how many there are",
    note = "a list has `items.len()`, and a signal is read: `words::books(count.get())`"
)]
pub trait Count {
    #[doc(hidden)]
    fn count(self) -> i128;
}

macro_rules! counts {
    ($($kind:ty),*) => {
        $(impl Count for $kind {
            fn count(self) -> i128 {
                self as i128
            }
        })*
    };
}

counts!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, usize);

impl Count for u128 {
    fn count(self) -> i128 {
        i128::try_from(self).unwrap_or(i128::MAX)
    }
}

/// A value in a text of `words!`, which is written where the text has its name.
#[doc(hidden)]
pub trait Value {
    fn write_in(&self, text: &mut String);
}

impl<T: Words> Value for T {
    fn write_in(&self, text: &mut String) {
        self.write_words(text);
    }
}

impl Translations {
    pub fn text(&self, at: usize) -> &'static str {
        self.texts[shown_among(self.languages).place].text(at)
    }

    pub fn with_values(&self, at: usize, values: &[&dyn Value]) -> String {
        let shown = shown_among(self.languages);
        let text = self.texts[shown.place].text(at);
        fill(text, shown.is_rtl, |place, filled| {
            values[place].write_in(filled);
        })
    }

    pub fn counted(&self, at: usize, count: i128, others: &[&dyn Value]) -> String {
        let shown = shown_among(self.languages);
        let text = self.texts[shown.place].form(at, count);
        fill(text, shown.is_rtl, |place, filled| {
            match place.checked_sub(1) {
                Some(place) => others[place].write_in(filled),
                None => write_count(count, filled),
            }
        })
    }
}

impl Translation {
    fn text(&self, at: usize) -> &'static str {
        let [start, end] = [at, at + 1].map(|at| self.starts[at] as usize);
        &self.letters[start..end]
    }

    // A language may say none in a way of its own, and need not have one for millions.
    fn form(&self, at: usize, count: i128) -> &'static str {
        let count = u64::try_from(count.unsigned_abs()).unwrap_or(u64::MAX);
        let none = Some(self.text(at)).filter(|_| count == 0);
        let forms = [none, Some(self.text(at + (self.plural)(count)))];
        let form = forms.into_iter().flatten().find(|text| !text.is_empty());
        form.unwrap_or_else(|| self.text(at + plurals::OTHER))
    }
}

fn fill(text: &str, is_rtl: bool, mut write: impl FnMut(usize, &mut String)) -> String {
    let mut filled = String::with_capacity(text.len() + ROOM_FOR_VALUES);
    let mut rest = text;
    while let Some(at) = rest.find(|letter| (FIRST_VALUE..=LAST_VALUE).contains(&letter)) {
        filled.push_str(&rest[..at]);
        let start = filled.len();
        write(usize::from(rest.as_bytes()[at]) - 1, &mut filled);
        if runs_against(&filled[start..], is_rtl) {
            filled.insert(start, ISOLATE);
            filled.push(END_OF_ISOLATE);
        }
        rest = &rest[at + 1..];
    }
    filled.push_str(rest);
    filled
}
