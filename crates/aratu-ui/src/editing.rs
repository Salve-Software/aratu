//! The text of a field with its cursor and selection, in bytes.

mod steps;

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::kept_text::FieldEdit;
use steps::{Step, Steps};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Grapheme,
    Word,
    Line(Range<usize>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Editing {
    pub(crate) text: String,
    pub(crate) cursor: usize,
    pub(crate) anchor: usize,
    pub(crate) objects: Vec<Range<usize>>,
    pub(crate) steps: Option<Box<Steps>>,
}

// Unicode's rules would end a word after each letter of these: Thai, Lao, Burmese, Khmer, Chinese
// and Japanese.
fn needs_dictionary(letter: char) -> bool {
    matches!(letter,
        '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{20000}'..='\u{3ffff}')
}

// Parts of so many bytes are compared at once.
const AT_ONCE: usize = 64;

fn alike_at_the_start(one: &[u8], other: &[u8]) -> usize {
    let parts = one.chunks_exact(AT_ONCE).zip(other.chunks_exact(AT_ONCE));
    let whole = AT_ONCE * parts.take_while(|(one, other)| one == other).count();
    let rest = one[whole..].iter().zip(&other[whole..]);
    whole + rest.take_while(|(one, other)| one == other).count()
}

fn alike_at_the_end(one: &[u8], other: &[u8]) -> usize {
    let parts = one.rchunks_exact(AT_ONCE).zip(other.rchunks_exact(AT_ONCE));
    let whole = AT_ONCE * parts.take_while(|(one, other)| one == other).count();
    let (one, other) = (&one[..one.len() - whole], &other[..other.len() - whole]);
    let rest = one.iter().rev().zip(other.iter().rev());
    whole + rest.take_while(|(one, other)| one == other).count()
}

impl Editing {
    pub(crate) fn new(text: String) -> Self {
        let end = text.len();
        Self {
            text,
            cursor: end,
            anchor: end,
            objects: Vec::new(),
            steps: None,
        }
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub(crate) fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub(crate) fn replace_text(&mut self, text: String) {
        let objects = std::mem::take(&mut self.objects);
        let steps = self.steps.take().map(|_| Box::default());
        *self = Self::new(text);
        (self.objects, self.steps) = (objects, steps);
    }

    pub(crate) fn restore(&mut self, text: String, (anchor, cursor): (usize, usize)) {
        let [anchor, cursor] = [anchor, cursor].map(|at| {
            (0..=at.min(text.len()))
                .rev()
                .find(|at| text.is_char_boundary(*at))
                .unwrap_or(0)
        });
        let is_same = !self.objects.is_empty() && self.text == text;
        let out_of_an_object = |at: usize, from: usize| match self.object_around(at) {
            Some(object) if is_same && at < from => object.start,
            Some(object) if is_same => object.end,
            _ => at,
        };
        let anchor = out_of_an_object(anchor, self.anchor);
        let cursor = out_of_an_object(cursor, self.cursor);
        let (before, places) = (std::mem::replace(&mut self.text, text), self.places());
        (self.cursor, self.anchor) = (cursor, anchor);
        if self.steps.is_some() && self.text != before {
            let FieldEdit { range, typed, .. } = self.change_from(&before, places[1]);
            self.note(Step {
                at: range.start,
                was: before[range].to_owned(),
                is: typed,
                places,
            });
        }
    }

    fn places(&self) -> [usize; 2] {
        [self.anchor, self.cursor]
    }

    fn note(&mut self, step: Step) {
        if let Some(steps) = &mut self.steps {
            steps.note(step);
        }
    }

    // The part that is another one than before: that at the caret, where several would do.
    pub(crate) fn change_from(&self, before: &str, from: usize) -> FieldEdit {
        let (old, new) = (before.as_bytes(), self.text.as_bytes());
        let after = alike_at_the_end(old, &new[self.cursor..]);
        let ends = [old.len() - after, new.len() - after];
        let end = (0..=after)
            .find(|less| before.is_char_boundary(ends[0] + less))
            .unwrap_or(0);
        let ends = ends.map(|at| at + end);
        let start = alike_at_the_start(&old[..ends[0]], &new[..ends[1]]);
        let start = before.floor_char_boundary(start);
        FieldEdit {
            range: start..ends[0],
            typed: self.text[start..ends[1]].to_owned(),
            from,
        }
    }

    fn object_around(&self, at: usize) -> Option<&Range<usize>> {
        let mut objects = self.objects.iter();
        objects.find(|object| object.start < at && at < object.end)
    }

    pub(crate) fn insert(&mut self, typed: &str) {
        self.replace_selected(typed, self.places());
    }

    fn replace_selected(&mut self, typed: &str, places: [usize; 2]) {
        let selection = self.selection();
        let is_change = !selection.is_empty() || !typed.is_empty();
        if self.steps.is_some() && is_change {
            self.note(Step {
                at: selection.start,
                was: self.text[selection.clone()].to_owned(),
                is: typed.to_owned(),
                places,
            });
        }
        self.text.replace_range(selection.clone(), typed);
        self.cursor = selection.start + typed.len();
        self.anchor = self.cursor;
    }

    pub(crate) fn undo(&mut self) {
        let step = self.steps.as_mut().and_then(|steps| steps.go_back());
        if let Some(Step {
            at,
            was,
            is,
            places,
        }) = step
        {
            self.text.replace_range(*at..at + is.len(), was);
            [self.anchor, self.cursor] = *places;
        }
    }

    pub(crate) fn redo(&mut self) {
        let step = self.steps.as_mut().and_then(|steps| steps.go_on());
        if let Some(Step { at, was, is, .. }) = step {
            self.text.replace_range(*at..at + was.len(), is);
            (self.anchor, self.cursor) = (at + is.len(), at + is.len());
        }
    }

    pub(crate) fn backspace(&mut self, unit: Unit) {
        let places = self.places();
        if self.cursor == self.anchor {
            self.cursor = match self.before(self.cursor, unit) {
                stuck if stuck == self.cursor => self.before(stuck, Unit::Grapheme),
                before => before,
            };
        }
        self.replace_selected("", places);
    }

    pub(crate) fn delete(&mut self, unit: Unit) {
        let places = self.places();
        if self.cursor == self.anchor {
            self.cursor = match self.after(self.cursor, unit) {
                stuck if stuck == self.cursor => self.after(stuck, Unit::Grapheme),
                after => after,
            };
        }
        self.replace_selected("", places);
    }

    pub(crate) fn left(&mut self, unit: Unit, extend: bool) {
        self.cursor = match (extend, self.cursor == self.anchor) {
            (false, false) if unit == Unit::Grapheme => self.selection().start,
            _ => self.before(self.cursor, unit),
        };
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub(crate) fn right(&mut self, unit: Unit, extend: bool) {
        self.cursor = match (extend, self.cursor == self.anchor) {
            (false, false) if unit == Unit::Grapheme => self.selection().end,
            _ => self.after(self.cursor, unit),
        };
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub(crate) fn select(&mut self, range: Range<usize>) {
        (self.anchor, self.cursor) = (range.start, range.end);
    }

    pub(crate) fn word_at(&self, at: usize) -> Range<usize> {
        let at = self.text.floor_char_boundary(at);
        if let Some(object) = self.objects.iter().find(|object| object.contains(&at)) {
            return object.clone();
        }
        let line = self.line_at(at);
        let words = self.text[line.clone()].split_word_bound_indices();
        let words = words.map(|(start, word)| line.start + start..line.start + start + word.len());
        let word = words.take_while(|word| word.start <= at).last();
        let word = word.unwrap_or(line);
        let of_dictionary = self.dictionary_word(at.min(word.end.saturating_sub(1)));
        of_dictionary.unwrap_or(word)
    }

    fn dictionary_word(&self, at: usize) -> Option<Range<usize>> {
        let at = self.text.floor_char_boundary(at);
        let (before, after) = self.text.split_at(at);
        if !after.starts_with(needs_dictionary) {
            return None;
        }
        let find_breaks = aratu_shell::text_platform().word_breaks?;
        let start = before.trim_end_matches(needs_dictionary).len();
        let end = self.text.len() - after.trim_start_matches(needs_dictionary).len();
        let breaks = find_breaks(&self.text[start..end]).into_iter();
        let is_before = |word: &usize| *word <= at;
        let (before, after): (Vec<_>, Vec<_>) =
            breaks.map(|word| start + word).partition(is_before);
        Some(*before.last().unwrap_or(&start)..*after.first().unwrap_or(&end))
    }

    pub(crate) fn line_at(&self, at: usize) -> Range<usize> {
        let start = self.text[..at].rfind('\n').map_or(0, |end| end + 1);
        let end = self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |end| at + end);
        start..end
    }

    pub(crate) fn place(&mut self, at: usize, extend: bool) {
        [self.cursor, _] = self.limits_around(at);
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub(crate) fn nearest_limit(&self, at: usize) -> usize {
        let at = at.min(self.text.len());
        let [before, after] = self.limits_around(at);
        if at - before <= after.saturating_sub(at) {
            before
        } else {
            after
        }
    }

    // Where the letter at a place starts, and where the next one does or the line ends.
    fn limits_around(&self, at: usize) -> [usize; 2] {
        let at = self.text.floor_char_boundary(at);
        if let Some(object) = self.object_around(at) {
            return [object.start, object.end];
        }
        let line = self.line_at(at);
        let letters = &self.text[line.clone()];
        let mut cursor = GraphemeCursor::new(at - line.start, letters.len(), true);
        let mut before = Some(at - line.start);
        let mut objects = self.objects.iter();
        let is_beside_one = objects.any(|object| [object.start, object.end].contains(&at));
        if !is_beside_one && cursor.is_boundary(letters, 0) != Ok(true) {
            before = cursor.prev_boundary(letters, 0).ok().flatten();
        }
        let start = before.unwrap_or(0);
        cursor.set_cursor(start);
        let end = cursor.next_boundary(letters, 0).ok().flatten();
        let [start, end] = [start, end.unwrap_or(letters.len())].map(|limit| line.start + limit);
        let after_an_object = self.object_around(start).map(|object| object.end);
        let before_an_object = self.object_around(end).map(|object| object.start);
        [
            after_an_object.unwrap_or(start),
            before_an_object.unwrap_or(end),
        ]
    }

    fn before(&self, at: usize, unit: Unit) -> usize {
        let to = self.letter_before(at, unit);
        self.object_around(to).map_or(to, |object| object.start)
    }

    fn after(&self, at: usize, unit: Unit) -> usize {
        let to = self.letter_after(at, unit);
        self.object_around(to).map_or(to, |object| object.end)
    }

    fn letter_before(&self, at: usize, unit: Unit) -> usize {
        let head = &self.text[..at];
        match unit {
            Unit::Grapheme => head
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(start, _)| start),
            Unit::Word => head
                .split_word_bound_indices()
                .rev()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(0, |(start, part)| {
                    let word = self.dictionary_word(start + part.len() - 1);
                    word.map_or(start, |word| word.start)
                }),
            Unit::Line(line) => line.start.min(at),
        }
    }

    fn letter_after(&self, at: usize, unit: Unit) -> usize {
        let tail = &self.text[at..];
        match unit {
            Unit::Grapheme => at + tail.graphemes(true).next().map_or(0, str::len),
            Unit::Word => tail
                .split_word_bound_indices()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(self.text.len(), |(start, part)| {
                    let word = self.dictionary_word(at + start);
                    word.map_or(at + start + part.len(), |word| word.end)
                }),
            Unit::Line(line) => line.end.max(at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_letter_to_the_caret_whoever_moves_it() {
        let names = |text: &str| {
            let mut editing = Editing::new(text.to_owned());
            editing.objects.push(4..8);
            editing
        };
        let mut editing = names("Ask @Ana.");
        for (from, to, wanted) in [(8, 7, 4), (4, 5, 8), (9, 6, 4), (0, 3, 3)] {
            editing.select(from..from);
            editing.restore("Ask @Ana.".to_owned(), (to, to));
            assert_eq!(editing.selection(), wanted..wanted, "from {from} to {to}");
        }
        let joined = names("Ask @Ana\u{1f3fd}");
        assert_eq!([7, 8, 9].map(|at| joined.nearest_limit(at)), [8, 8, 8]);
    }

    #[test]
    fn a_restored_state_falls_back_to_character_boundaries() {
        let mut editing = Editing::new("before".to_owned());
        editing.restore("a\u{1f980}b".to_owned(), (3, 99));
        assert_eq!((editing.anchor, editing.cursor), (1, 6));
        assert_eq!(editing.text, "a\u{1f980}b");
    }

    #[test]
    fn a_place_goes_to_the_nearest_limit_of_a_letter() {
        let editing = Editing::new("a\u{1f980}e\u{301}\nb".to_owned());
        let nearest = |at| editing.nearest_limit(at);
        assert_eq!([0, 1, 5, 8, 9, 10].map(nearest), [0, 1, 5, 8, 9, 10]);
        assert_eq!([2, 3, 4].map(nearest), [1, 1, 5], "in the crab");
        assert_eq!(
            [6, 7].map(nearest),
            [5, 8],
            "between a letter and its accent"
        );
        assert_eq!([11, usize::MAX].map(nearest), [10, 10]);
        assert_eq!(Editing::default().nearest_limit(3), 0);
    }

    // Every place in texts whose letters depend on what is before them: flags, families, syllables.
    #[test]
    fn the_limits_around_a_place_are_those_of_the_letters_of_its_line() {
        let letters = [
            "a",
            "e\u{301}",
            "\u{1f1e7}\u{1f1f7}",
            "\u{1f1e7}",
            "\u{1f468}\u{200d}\u{1f469}",
            "\u{1f44d}\u{1f3fd}",
            "\u{1100}\u{1161}",
            "\u{915}\u{94d}\u{937}",
            "\r\n",
            "\n",
            "\r",
            "\u{200d}",
            "\u{301}",
            " ",
        ];
        let mut seed = 7_u32;
        for _ in 0..2_000 {
            let some = (0..9).map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                letters[(seed >> 16) as usize % letters.len()]
            });
            let mut editing = Editing::new(some.collect());
            let text = editing.text.clone();
            let lines = text.split('\n').scan(0, |from, line| {
                let start = std::mem::replace(from, *from + line.len() + 1);
                Some((start, line))
            });
            let limits = lines.flat_map(|(start, line)| {
                let starts = line.grapheme_indices(true).map(move |(at, _)| start + at);
                starts.chain([start + line.len()])
            });
            let limits: Vec<usize> = limits.collect();
            for at in 0..=text.len() + 1 {
                let there = text.floor_char_boundary(at);
                let line = editing.line_at(there);
                let mut of_line = limits
                    .iter()
                    .filter(|limit| (line.start..=line.end).contains(limit));
                let near = of_line
                    .clone()
                    .min_by_key(|limit| limit.abs_diff(at.min(text.len())));
                assert_eq!(Some(&editing.nearest_limit(at)), near, "{at} in {text:?}");
                editing.place(at, false);
                let under = of_line.rfind(|limit| **limit <= at);
                assert_eq!(Some(&editing.cursor), under, "{at} in {text:?}");
            }
        }
    }

    fn at(text: &str, cursor: usize) -> Editing {
        Editing {
            text: text.into(),
            cursor,
            anchor: cursor,
            ..Editing::default()
        }
    }

    #[test]
    fn typing_goes_in_at_the_cursor_and_moves_it_on() {
        let mut editing = at("helo", 3);
        editing.insert("l");
        assert_eq!((editing.text.as_str(), editing.cursor), ("hello", 4));
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut editing = at("hello world", 11);
        editing.anchor = 6;
        editing.insert("crab");
        assert_eq!(editing.text, "hello crab");
        assert_eq!(editing.selection(), 10..10);
    }

    #[test]
    fn backspace_takes_a_whole_grapheme() {
        let mut editing = Editing::new("café 👍🏽".into());
        editing.backspace(Unit::Grapheme);
        assert_eq!(
            editing.text, "café ",
            "the thumb and its skin tone go together"
        );
        editing.backspace(Unit::Grapheme);
        editing.backspace(Unit::Grapheme);
        assert_eq!(editing.text, "caf");
    }

    #[test]
    fn backspace_by_word_takes_the_word_and_the_space_after_it() {
        let mut editing = Editing::new("one two  ".into());
        editing.backspace(Unit::Word);
        assert_eq!(editing.text, "one ");
        editing.backspace(Unit::Line(0..4));
        assert_eq!(editing.text, "");
    }

    #[test]
    fn delete_takes_what_follows_the_cursor() {
        let mut editing = at("one two three", 3);
        editing.delete(Unit::Grapheme);
        assert_eq!(editing.text, "onetwo three");
        editing.delete(Unit::Word);
        assert_eq!(editing.text, "one three");
        editing.delete(Unit::Line(0..9));
        assert_eq!(editing.text, "one");
    }

    #[test]
    fn a_selection_is_deleted_whole_by_either_key() {
        let mut editing = at("abcdef", 1);
        editing.cursor = 4;
        editing.backspace(Unit::Word);
        assert_eq!((editing.text.as_str(), editing.cursor), ("aef", 1));
    }

    #[test]
    fn words_skip_the_spaces_and_punctuation_around_them() {
        let mut editing = at("say: hello, crab", 16);
        editing.left(Unit::Word, false);
        assert_eq!(editing.cursor, 12);
        editing.left(Unit::Word, false);
        assert_eq!(editing.cursor, 10, "the comma is a word of its own");
        editing.right(Unit::Word, false);
        assert_eq!(editing.cursor, 11);
        editing.right(Unit::Word, false);
        assert_eq!(editing.cursor, 16);
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn words_without_spaces_between_are_told_apart_by_the_dictionary() {
        let text = "ฉันชอบภาษา (今天天气) ok";
        let bytes = |word: &str| {
            let start = text.find(word).expect("a word of the text");
            start..start + word.len()
        };
        let mut editing = at(text, bytes("ภาษา").start + 3);
        for word in ["ฉัน", "ชอบ", "ภาษา", "今天", "天气", "ok"] {
            assert_eq!(editing.word_at(bytes(word).start), bytes(word));
            assert_eq!(editing.word_at(bytes(word).end - 1), bytes(word));
        }
        editing.left(Unit::Word, false);
        assert_eq!(editing.cursor, bytes("ภาษา").start);
        editing.left(Unit::Word, false);
        assert_eq!(editing.cursor, bytes("ชอบ").start);
        editing.right(Unit::Word, true);
        assert_eq!(editing.selected(), "ชอบ");

        let mut editing = Editing::new("ฉันชอบ".into());
        assert_eq!(
            &editing.text[editing.word_at(99)],
            "ชอบ",
            "the last, at the end"
        );
        editing.backspace(Unit::Word);
        assert_eq!(editing.text, "ฉัน");
    }

    #[test]
    fn shift_extends_the_selection_from_the_anchor() {
        let mut editing = at("hello", 5);
        editing.left(Unit::Grapheme, true);
        editing.left(Unit::Grapheme, true);
        assert_eq!((editing.selection(), editing.selected()), (3..5, "lo"));
        editing.left(Unit::Line(0..5), true);
        assert_eq!(editing.selected(), "hello");
    }

    #[test]
    fn an_arrow_without_shift_collapses_the_selection_to_its_side() {
        let mut editing = at("hello", 1);
        editing.cursor = 4;
        editing.left(Unit::Grapheme, false);
        assert_eq!(editing.selection(), 1..1);
        editing.anchor = 4;
        editing.right(Unit::Grapheme, false);
        assert_eq!(editing.selection(), 4..4);
    }

    #[test]
    fn the_cursor_stops_at_both_ends() {
        let mut editing = at("ab", 0);
        editing.left(Unit::Grapheme, false);
        editing.backspace(Unit::Grapheme);
        assert_eq!((editing.text.as_str(), editing.cursor), ("ab", 0));
        editing.right(Unit::Line(0..2), false);
        editing.right(Unit::Word, false);
        editing.delete(Unit::Grapheme);
        assert_eq!((editing.text.as_str(), editing.cursor), ("ab", 2));
    }

    #[test]
    fn a_click_inside_a_grapheme_lands_at_its_start() {
        let mut editing = Editing::new("e\u{301}x".into());
        editing.place(2, false);
        assert_eq!(editing.cursor, 0, "inside the accented e");
        editing.place(3, true);
        assert_eq!((editing.cursor, editing.anchor), (3, 0));
        editing.place(99, false);
        assert_eq!(editing.cursor, 4);
    }

    #[test]
    fn a_place_inside_a_grapheme_goes_back_to_its_start_in_any_line() {
        let text = "one\n\ncafe\u{301} 👍🏽 two\n";
        for before in ["", "a crab\n"] {
            let text = format!("{before}{text}");
            let bounds: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
            let mut editing = Editing::new(text.clone());
            for at in 0..=text.len() + 1 {
                editing.place(at, false);
                let start = bounds.iter().copied().rfind(|start| *start <= at);
                let wanted = if at >= text.len() {
                    text.len()
                } else {
                    start.unwrap_or(0)
                };
                assert_eq!(editing.cursor, wanted, "{at} in {text:?}");
            }
        }
    }

    #[test]
    fn text_replaced_from_outside_puts_the_cursor_at_its_end() {
        let mut editing = at("crabs", 2);
        editing.anchor = 4;
        editing.replace_text("açaí".into());
        assert_eq!(editing.selection(), 6..6);
        editing.replace_text(String::new());
        assert_eq!(editing.selection(), 0..0);
    }

    #[test]
    fn deleting_a_line_at_its_edge_takes_what_ends_it() {
        let mut editing = at("ab\ncd\nef", 3);
        editing.backspace(Unit::Line(3..5));
        assert_eq!((editing.text.as_str(), editing.cursor), ("abcd\nef", 2));
        editing.right(Unit::Line(0..4), false);
        editing.delete(Unit::Line(0..4));
        assert_eq!(editing.text, "abcdef");
    }

    #[test]
    fn a_byte_is_in_a_word_and_in_a_line() {
        let editing = Editing::new("one two\nthree\n".into());
        assert_eq!(editing.word_at(5), 4..7);
        assert_eq!(editing.word_at(3), 3..4, "the blank between two");
        assert_eq!(editing.word_at(99), 14..14);
        assert_eq!(editing.word_at(13), 8..13, "the last of a line, at its end");
        assert_eq!(editing.line_at(9), 8..13);
        assert_eq!(editing.line_at(14), 14..14, "the empty one at the end");
    }
}
