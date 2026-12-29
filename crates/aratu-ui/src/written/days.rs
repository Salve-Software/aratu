//! Days and times in the words and in the order of the language.

use std::rc::Rc;

use super::pattern::{Pattern, Shown};
use super::relative::{self, Unit};
use super::{Writer, english, numbers, with};
use crate::tape::fact;
use crate::{Date, Moment, Time};

const PARTS: &str = "`EEEE` is the weekday, `d` the day, `MMMM` or `MMM` or `M` the month, `y` the year \
                     and `H:mm` the time";
const DAYS_OF_A_WEEK: i32 = 7;

impl Date {
    /// Writes some parts of the day as the language of the user does: `EEEE d MMMM` is "Thursday, January
    /// 15" or "quinta-feira, 15 de janeiro". `MMM` is a short month, `M` a number, and `y` the year.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn written(self, parts: &str) -> String {
        debug_assert!(
            !parts.contains(is_hour),
            "a `Date` has no hours, as in {parts:?}: a `Moment` and a `Time` do"
        );
        let shown = Shown {
            day: Some(self),
            time: None,
        };
        write(parts, shown)
    }

    /// Returns "Today", "Yesterday" or "Tomorrow" in the language of the user, and else what `written`
    /// does. Reactive: what reads it follows at midnight.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn written_from_today(self, parts: &str) -> String {
        match self.days_since_epoch() - Date::today().days_since_epoch() {
            distance @ -1..=1 => relative::written(distance, Unit::Day),
            _ => self.written(parts),
        }
    }
}

impl Time {
    /// Writes the time as the clock of the user shows it: "07:30" or "7:30 AM".
    pub fn written(self) -> String {
        let shown = Shown {
            day: None,
            time: Some(self),
        };
        write("H:mm", shown)
    }
}

impl Moment {
    /// Writes the day and the time where the user is, in the order of the language, as `d MMM H:mm`. The
    /// hours are those of the clock of the user, "7:30 PM" or "19:30". Reactive, as `date`.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn written(self, parts: &str) -> String {
        let shown = Shown {
            day: Some(self.date()),
            time: Some(self.time()),
        };
        write(parts, shown)
    }

    /// Writes when something came, as a list of messages does: the time today, "Yesterday", the weekday
    /// within a week, and else the day. Reactive: what reads it follows at midnight.
    pub fn written_briefly(self) -> String {
        let (day, today) = (self.date(), Date::today());
        match today.days_since_epoch() - day.days_since_epoch() {
            0 => self.time().written(),
            -1 | 1 => day.written_from_today("d"),
            2..DAYS_OF_A_WEEK => day.written("EEEE"),
            _ if day.year() == today.year() => day.written("d MMM"),
            _ => day.written("d MMM y"),
        }
    }
}

fn is_hour(letter: char) -> bool {
    matches!(letter, 'H' | 'h' | 'K' | 'k' | 'j')
}

#[cfg_attr(debug_assertions, track_caller)]
fn write(parts: &str, shown: Shown) -> String {
    let known = with(|writer| writer.patterns.get(parts).cloned());
    let pattern = known.unwrap_or_else(|| {
        let asked = Asked::read(parts);
        let pattern = with(|writer| Rc::new(writer.pattern(&asked)));
        with(|writer| {
            writer
                .patterns
                .insert(parts.to_owned(), Rc::clone(&pattern))
        });
        pattern
    });
    let zero = numbers::zero();
    pattern.write(shown, zero, with(|writer| writer.years_before))
}

// How many letters each part has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) weekday: usize,
    pub(super) day: usize,
    pub(super) month: usize,
    pub(super) year: usize,
    pub(super) has_time: bool,
}

impl Asked {
    #[cfg_attr(debug_assertions, track_caller)]
    fn read(parts: &str) -> Self {
        let mut asked = Self::default();
        let mut rest = parts;
        while let Some(letter) = rest.chars().next() {
            let count = rest.chars().take_while(|next| *next == letter).count();
            let (_, after) = rest.split_at(count * letter.len_utf8());
            let is_part = match letter {
                'E' | 'c' | 'e' => replace(&mut asked.weekday, count, 5),
                'd' => replace(&mut asked.day, count, 2),
                'M' | 'L' => replace(&mut asked.month, count, 5),
                'y' | 'u' => replace(&mut asked.year, count, 4),
                letter if is_hour(letter) => {
                    asked.has_time = true;
                    count <= 2
                }
                'm' | 'a' => count <= 2,
                _ => !letter.is_ascii_alphabetic(),
            };
            let run: String = std::iter::repeat_n(letter, count).collect();
            debug_assert!(is_part, "`{run}` in {parts:?} is no part of a day: {PARTS}");
            rest = after;
        }
        asked
    }

    fn skeleton(self, uses_24_hours: bool) -> String {
        let year = if self.year == 2 { 2 } else { self.year.min(1) };
        let counts = [
            ('y', year),
            ('M', self.month),
            ('E', self.weekday),
            ('d', self.day),
        ];
        let letters = counts.into_iter();
        let letters = letters.flat_map(|(letter, count)| std::iter::repeat_n(letter, count));
        let time = match (self.has_time, uses_24_hours) {
            (false, _) => "",
            (true, true) => "Hmm",
            (true, false) => "hmm",
        };
        letters.chain(time.chars()).collect()
    }
}

fn replace(known: &mut usize, count: usize, most: usize) -> bool {
    *known = count.min(most);
    count <= most
}

impl Writer {
    fn pattern(&mut self, asked: &Asked) -> Pattern {
        let uses_24_hours = self.uses_24_hours;
        let skeleton = asked.skeleton(uses_24_hours);
        let system = |tag: Option<&str>| {
            fact(
                || format!("pattern {skeleton}, {tag:?}"),
                || aratu_shell::written::date_pattern(&skeleton, tag),
            )
        };
        let pattern = self.ask(system, || english::pattern(*asked, uses_24_hours));
        Pattern::read(&pattern, self)
    }
}
