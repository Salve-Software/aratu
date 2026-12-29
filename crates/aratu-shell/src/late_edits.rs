//! What an input method writes in the field of another thread before it has seen what the app wrote there.

use std::collections::VecDeque;
use std::ops::Range;

use crate::EditState;

const MOST_KEPT: usize = 4;

#[derive(Debug, Default)]
pub(crate) struct Overwritten {
    last: i32,
    states: VecDeque<(i32, EditState)>,
}

impl Overwritten {
    pub(crate) fn note(&mut self, had: Option<EditState>) -> i32 {
        match had {
            Some(had) => self.states.push_back((self.last, had)),
            None => self.states.clear(),
        }
        if self.states.len() > MOST_KEPT {
            self.states.pop_front();
        }
        self.last = self.last.wrapping_add(1);
        self.last
    }

    pub(crate) fn had_seen_all(&mut self, number: i32) -> bool {
        let had_seen_all = number == self.last;
        if had_seen_all {
            self.states.clear();
        }
        had_seen_all
    }

    pub(crate) fn join(
        &mut self,
        number: i32,
        written: EditState,
        now: &EditState,
    ) -> Option<EditState> {
        let mut states = self.states.iter();
        let at = states.position(|(earlier, _)| *earlier == number)?;
        self.states.drain(..at);
        let (_, had) = self.states.front_mut()?;
        let before = std::mem::replace(had, written);
        with_change(now, &before.text, &had.text)
    }
}

// The part of a text that is another one in the next text, and what is there.
fn change<'a>(text: &str, next: &'a str) -> (Range<usize>, &'a str) {
    let is_alike = |(one, other): &(char, char)| one == other;
    let length = |letters: usize, (one, _): (char, char)| letters + one.len_utf8();
    let ahead = text.chars().zip(next.chars()).take_while(is_alike);
    let start = ahead.fold(0, length);
    let (rest, next) = (&text[start..], &next[start..]);
    let behind = rest
        .chars()
        .rev()
        .zip(next.chars().rev())
        .take_while(is_alike);
    let end = behind.fold(0, length);
    (start..text.len() - end, &next[..next.len() - end])
}

// Where both changed the same letters, those of the app stay.
fn with_change(now: &EditState, before: &str, after: &str) -> Option<EditState> {
    let (written, typed) = change(before, after);
    let (by_app, put) = change(before, &now.text);
    let start = if written.start >= by_app.end {
        by_app.start + put.len() + written.start - by_app.end
    } else if written.end <= by_app.start {
        written.start
    } else {
        return None;
    };
    if written.is_empty() && typed.is_empty() {
        return None;
    }
    let mut text = now.text.clone();
    text.replace_range(start..start + written.len(), typed);
    let caret = start + typed.len();
    Some(EditState {
        text,
        anchor: caret,
        cursor: caret,
        composing: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> EditState {
        EditState {
            text: text.to_owned(),
            anchor: text.len(),
            cursor: text.len(),
            composing: None,
        }
    }

    fn joined(before: &str, now: &str, after: &str) -> Option<String> {
        let mut overwritten = Overwritten::default();
        let seen = overwritten.note(None);
        let last = overwritten.note(Some(at_end(before)));
        assert!(overwritten.had_seen_all(last) && !overwritten.had_seen_all(seen));
        overwritten.note(Some(at_end(before)));
        let joined = overwritten.join(last, at_end(after), &at_end(now))?;
        let (ahead, behind) = joined.text.split_at(joined.cursor);
        Some(format!("{ahead}|{behind}"))
    }

    #[test]
    fn letters_that_are_typed_while_the_app_writes_are_kept() {
        let kept = |before, now, after| joined(before, now, after).expect("a change");
        assert_eq!(kept("a", "A", "ab"), "Ab|", "capitals");
        assert_eq!(kept("119", "(11) 9", "1198"), "(11) 98|", "a mask");
        assert_eq!(kept("hi", "", "hi!"), "!|", "a message that was sent");
        assert_eq!(kept("one", "one\n", "oxne"), "ox|ne\n");
        assert_eq!(kept("one two", "One two", "one to"), "One t|o");
        assert_eq!(kept("caf\u{e9}", "Caf\u{e9}", "caf\u{e9}s"), "Caf\u{e9}s|");
    }

    #[test]
    fn what_the_app_wrote_stays_where_both_wrote() {
        assert_eq!(joined("teh", "", "the "), None, "a word that is gone");
        assert_eq!(joined("a", "A", "a"), None, "only the caret moved");
    }

    #[test]
    fn each_letter_comes_once() {
        let mut overwritten = Overwritten::default();
        let seen = overwritten.note(None);
        assert!(overwritten.had_seen_all(seen));
        overwritten.note(Some(at_end("a")));
        let first = overwritten.join(seen, at_end("ab"), &at_end("A"));
        assert_eq!(first, Some(at_end("Ab")));
        overwritten.note(Some(at_end("A")));
        let second = overwritten.join(seen, at_end("abc"), &at_end("Ab"));
        assert_eq!(second, Some(at_end("Abc")));
    }

    #[test]
    fn letters_for_a_field_that_was_left_are_not_for_the_next() {
        let mut overwritten = Overwritten::default();
        let seen = overwritten.note(None);
        overwritten.note(None);
        assert_eq!(overwritten.join(seen, at_end("ab"), &at_end("next")), None);
    }

    #[test]
    fn few_states_are_kept() {
        let mut overwritten = Overwritten::default();
        let numbers = [0; 9].map(|_| overwritten.note(Some(at_end("a"))));
        let mut keeps = |at: usize| {
            let joined = overwritten.join(numbers[at], at_end("ab"), &at_end("A"));
            joined.is_some()
        };
        assert!(!keeps(3), "from long ago");
        assert!(keeps(7));
    }
}
