//! The order of the parts of a day and a time in a language, and what is written between them.

use super::{Names, Writer};
use crate::{Date, Time};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Year,
    Month,
    Day,
    Weekday,
    Hour,
    HourOf12,
    Minute,
    HalfOfDay,
}

enum Piece {
    Text(String),
    Number(Field, usize),
    Name(Field, Names),
}

pub(super) struct Pattern(Vec<Piece>);

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shown {
    pub(super) day: Option<Date>,
    pub(super) time: Option<Time>,
}

impl Shown {
    fn value(self, field: Field, years_before: i32) -> i32 {
        let day = |of: fn(Date) -> i32| self.day.map_or(0, of);
        let hour = i32::from(self.time.unwrap_or_default().hour());
        match field {
            Field::Year => day(Date::year) + years_before,
            Field::Month => day(|day| day.month().into()),
            Field::Day => day(|day| day.day().into()),
            Field::Weekday => day(|day| day.weekday().into()),
            Field::Hour => hour,
            Field::HourOf12 => (hour + 11) % 12 + 1,
            Field::Minute => i32::from(self.time.unwrap_or_default().minute()),
            Field::HalfOfDay => i32::from(hour >= 12),
        }
    }
}

impl Pattern {
    // As the systems have them: letters stand for a part, but not what is between `'`.
    pub(super) fn read(pattern: &str, writer: &mut Writer) -> Self {
        let mut pieces = Self(Vec::new());
        let mut rest = pattern;
        while let Some(first) = rest.chars().next() {
            let end = match first {
                '\'' => rest[1..].find('\'').map_or(rest.len(), |at| at + 2),
                _ => run_length(rest, first),
            };
            let (piece, after) = rest.split_at(end);
            match first {
                '\'' if piece == "''" => pieces.add_text("'"),
                '\'' => pieces.add_text(piece.trim_matches('\'')),
                letter if letter.is_ascii_alphabetic() => pieces.add_field(letter, end, writer),
                _ => pieces.add_text(piece),
            }
            rest = after;
        }
        pieces
    }

    fn add_text(&mut self, more: &str) {
        match self.0.last_mut() {
            Some(Piece::Text(text)) => text.push_str(more),
            _ => self.0.push(Piece::Text(more.to_owned())),
        }
    }

    fn add_field(&mut self, letter: char, count: usize, writer: &mut Writer) {
        let mut name = |field, [short, wide, narrow]: [&'static str; 3]| {
            let part = match count {
                4 => wide,
                5 => narrow,
                _ => short,
            };
            Piece::Name(field, writer.names(part))
        };
        let piece = match letter {
            'y' => Piece::Number(Field::Year, count),
            'M' if count > 2 => name(Field::Month, ["MMM", "MMMM", "MMMMM"]),
            'L' if count > 2 => name(Field::Month, ["LLL", "LLLL", "LLLLL"]),
            'M' | 'L' => Piece::Number(Field::Month, count),
            'd' => Piece::Number(Field::Day, count),
            'E' => name(Field::Weekday, ["EEE", "EEEE", "EEEEE"]),
            'c' | 'e' => name(Field::Weekday, ["ccc", "cccc", "ccccc"]),
            'H' | 'k' => Piece::Number(Field::Hour, count),
            'h' | 'K' => Piece::Number(Field::HourOf12, count),
            'm' => Piece::Number(Field::Minute, count),
            'a' | 'b' | 'B' => Piece::Name(Field::HalfOfDay, writer.names("a")),
            _ => return,
        };
        self.0.push(piece);
    }

    pub(super) fn write(&self, shown: Shown, zero: char, years_before: i32) -> String {
        let mut text = String::new();
        for piece in &self.0 {
            match piece {
                Piece::Text(between) => text.push_str(between),
                Piece::Name(field, names) => {
                    let at = shown.value(*field, years_before);
                    let at = if *field == Field::Month { at - 1 } else { at };
                    let name = usize::try_from(at).ok().and_then(|at| names.get(at));
                    text.extend(name.map(String::as_str));
                }
                Piece::Number(field, count) => {
                    let number = shown.value(*field, years_before);
                    let is_short_year = *field == Field::Year && *count == 2;
                    let number = if is_short_year {
                        number.rem_euclid(100)
                    } else {
                        number
                    };
                    write_digits(number, *count, zero, &mut text);
                }
            }
        }
        text
    }
}

fn run_length(text: &str, first: char) -> usize {
    let next = text.char_indices().find(|(_, letter)| *letter != first);
    next.map_or(text.len(), |(at, _)| at)
}

fn write_digits(number: i32, least: usize, zero: char, text: &mut String) {
    if number < 0 {
        text.push('-');
    }
    let digits = format!("{:0least$}", number.unsigned_abs());
    text.extend(digits.bytes().map(|digit| digit_from(zero, digit)));
}

pub(super) fn digit_from(zero: char, ascii: u8) -> char {
    char::from_u32(u32::from(zero) + u32::from(ascii - b'0')).unwrap_or(char::from(ascii))
}
