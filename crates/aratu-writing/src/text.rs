//! A text whose letters and lines have styles.

use std::fmt;
use std::ops::Range;
use std::rc::Rc;

use aratu_ui::KeptBox;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};

/// A text with words in bold, headings, lists and links. A place in it is a byte of `plain()`, where
/// each line but the last ends with `\n`. A clone shares the lines.
#[derive(Clone)]
pub struct RichText {
    lines: Rc<Vec<Rc<Line>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) line: usize,
    pub(crate) byte: usize,
}

impl Default for RichText {
    fn default() -> Self {
        Self::of(vec![Line::default()])
    }
}

impl PartialEq for RichText {
    fn eq(&self, other: &Self) -> bool {
        let is_one = |(one, other): (&Rc<Line>, &Rc<Line>)| Rc::ptr_eq(one, other) || one == other;
        let mut lines = self.lines.iter().zip(other.lines.iter());
        self.is_shared_with(other) || self.lines.len() == other.lines.len() && lines.all(is_one)
    }
}

impl fmt::Debug for RichText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RichText({:?})", self.to_markdown())
    }
}

impl From<&str> for RichText {
    fn from(plain: &str) -> Self {
        Self::styled(plain, &Style::default())
    }
}

impl From<String> for RichText {
    fn from(plain: String) -> Self {
        Self::from(plain.as_str())
    }
}

// Kept as Markdown, so that it can be read without this.
impl Serialize for RichText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_markdown())
    }
}

impl<'de> Deserialize<'de> for RichText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|text| Self::from_markdown(&text))
    }
}

impl RichText {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn of(lines: Vec<Line>) -> Self {
        Self {
            lines: Rc::new(lines.into_iter().map(Rc::new).collect()),
        }
    }

    pub(crate) fn styled(plain: &str, style: &Style) -> Self {
        let line = |text: &str| {
            let mut line = Line::default();
            line.push(text.trim_end_matches('\r'), style);
            line
        };
        Self::of(plain.split('\n').map(line).collect())
    }

    pub(crate) fn lines(&self) -> &[Rc<Line>] {
        &self.lines
    }

    /// Returns the letters without their styles.
    pub fn plain(&self) -> String {
        let mut plain = String::with_capacity(self.len());
        for (at, line) in self.lines.iter().enumerate() {
            if at > 0 {
                plain.push('\n');
            }
            plain.push_str(&line.text);
        }
        plain
    }

    /// Returns how many bytes `plain()` has.
    pub fn len(&self) -> usize {
        let letters: usize = self.lines.iter().map(|line| line.text.len()).sum();
        letters + self.lines.len() - 1
    }

    /// Returns whether it has no letter, no heading and no item.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    // Whether it is the same text, and not only one with the same letters.
    pub(crate) fn is_shared_with(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.lines, &other.lines)
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = (Range<usize>, &Style)> {
        let mut start = 0;
        self.lines.iter().flat_map(move |line| {
            let own = start;
            start += line.text.len() + 1;
            let runs = line.runs();
            runs.map(move |(run, style)| (own + run.start..own + run.end, style))
        })
    }

    pub(crate) fn objects(&self) -> Vec<Range<usize>> {
        let objects = self.runs().filter(|(_, style)| style.stands_for.is_some());
        objects.map(|(run, _)| run).collect()
    }

    pub(crate) fn has_boxes(&self) -> bool {
        let mut lines = self.lines.iter();
        lines.any(|line| matches!(line.kind, LineKind::Check(_)))
    }

    pub(crate) fn boxes(&self) -> Vec<KeptBox> {
        let mut start = 0;
        let lines = self.lines.iter().enumerate().filter_map(|(line, own)| {
            let letters = start..start + own.text.len();
            start = letters.end + 1;
            let LineKind::Check(is_checked) = own.kind else {
                return None;
            };
            Some(KeptBox {
                line,
                letters,
                is_checked,
            })
        });
        lines.collect()
    }

    pub(crate) fn check(&mut self, line: usize) {
        if let Some(LineKind::Check(is_done)) = self.lines.get(line).map(|line| line.kind) {
            self.change_lines(line..line + 1, |line| {
                line.become_a(LineKind::Check(!is_done));
            });
        }
    }

    pub(crate) fn object_at(&self, at: usize) -> Option<Rc<str>> {
        let place = self.place_of(at);
        let mut runs = self.lines[place.line].runs();
        let (_, style) = runs.find(|(run, _)| run.contains(&place.byte))?;
        style.stands_for.clone()
    }

    pub(crate) fn place_of(&self, at: usize) -> Place {
        let mut byte = at;
        for (line, own) in self.lines.iter().enumerate() {
            if byte <= own.text.len() {
                let byte = own.text.floor_char_boundary(byte);
                return Place { line, byte };
            }
            byte -= own.text.len() + 1;
        }
        let line = self.lines.len() - 1;
        let byte = self.lines[line].text.len();
        Place { line, byte }
    }

    pub(crate) fn start_of(&self, line: usize) -> usize {
        self.lines[..line]
            .iter()
            .map(|line| line.text.len() + 1)
            .sum()
    }

    pub(crate) fn lines_in(&self, range: &Range<usize>) -> Range<usize> {
        self.place_of(range.start).line..self.place_of(range.end).line + 1
    }

    pub(crate) fn whole(&self, range: Range<usize>) -> Range<usize> {
        let object = |at: usize| {
            let Place { line, byte } = self.place_of(at);
            let around = self.lines[line].object_around(byte)?;
            let start = at - byte;
            Some(start + around.start..start + around.end)
        };
        let start = object(range.start).map_or(range.start, |around| around.start);
        let end = object(range.end).map_or(range.end, |around| around.end);
        if range.is_empty() {
            end..end
        } else {
            start..end
        }
    }

    /// Returns a part of it. A few words of a heading are only words, and the whole line is a heading.
    pub fn slice(&self, range: Range<usize>) -> Self {
        let range = self.whole(range);
        let [from, to] = [range.start, range.end].map(|at| self.place_of(at));
        let part = |line: usize| {
            let own = &self.lines[line];
            let start = if line == from.line { from.byte } else { 0 };
            let end = if line == to.line {
                to.byte
            } else {
                own.text.len()
            };
            own.part(start..end)
        };
        let mut lines: Vec<Line> = (from.line..=to.line).map(part).collect();
        if let [words] = lines.as_mut_slice()
            && words.text.len() < self.lines[from.line].text.len()
        {
            words.become_a(LineKind::Plain);
        }
        Self::of(lines)
    }

    /// Puts a text in the place of a part of this one. If it has several lines, the last of them goes on
    /// with what comes after the part.
    pub fn replace(&mut self, range: Range<usize>, by: impl Into<Self>) {
        let (range, by) = (self.whole(range), by.into());
        let [from, to] = [range.start, range.end].map(|at| self.place_of(at));
        let before = self.lines[from.line].part(0..from.byte);
        let last = &self.lines[to.line];
        let after = last.part(to.byte..last.text.len());
        let (begin, rest) = by.lines.split_first().expect("a line at least");
        let is_free = before.text.is_empty();
        let mut first = match (is_free, begin.kind, before.kind) {
            (true, LineKind::Plain, LineKind::Plain) if by.is_empty() => after.with_no_letters(),
            (true, LineKind::Plain, _) | (false, ..) => before,
            (true, ..) => begin.with_no_letters(),
        };
        first.append(begin);
        let mut lines = vec![first];
        lines.extend(rest.iter().map(|line| Line::clone(line)));
        if let Some(last) = lines.last_mut() {
            last.append(&after);
        }
        let own = Rc::make_mut(&mut self.lines);
        own.splice(from.line..=to.line, lines.into_iter().map(Rc::new));
    }

    pub(crate) fn change_lines(&mut self, lines: Range<usize>, change: impl Fn(&mut Line)) {
        let own = Rc::make_mut(&mut self.lines);
        for line in &mut own[lines] {
            let mut changed = Line::clone(line);
            change(&mut changed);
            if changed != **line {
                *line = Rc::new(changed);
            }
        }
    }

    fn change_letters(&mut self, range: Range<usize>, change: impl Fn(&mut Style)) {
        let range = self.whole(range);
        let [from, to] = [range.start, range.end].map(|at| self.place_of(at));
        for at in from.line..=to.line {
            let length = self.lines[at].text.len();
            let start = if at == from.line { from.byte } else { 0 };
            let end = if at == to.line { to.byte } else { length };
            if start < end {
                self.change_lines(at..at + 1, |line| line.change(start..end, &change));
            }
        }
    }

    /// Gives a style to a part of the letters.
    pub fn mark(&mut self, range: Range<usize>, mark: &Mark) {
        self.change_letters(range, |style| style.set(mark, true));
    }

    /// Takes a style from a part of the letters.
    pub fn unmark(&mut self, range: Range<usize>, mark: &Mark) {
        self.change_letters(range, |style| style.set(mark, false));
    }

    pub(crate) fn styles_in(&self, range: &Range<usize>) -> impl Iterator<Item = &Style> {
        let lines = self.lines_in(range);
        let mut start = self.start_of(lines.start);
        let range = range.clone();
        self.lines[lines].iter().flat_map(move |line| {
            let own = start;
            start += line.text.len() + 1;
            let range = range.clone();
            let within = move |run: &Range<usize>| {
                own + run.start < range.end && range.start < own + run.end
            };
            let runs = line.runs().filter(move |(run, _)| within(run));
            runs.map(|(_, style)| style)
        })
    }

    pub(crate) fn style_around(&self, at: usize) -> Option<Style> {
        let place = self.place_of(at);
        let mut runs = self.lines()[place.line].runs();
        let around = runs.find(|(run, _)| run.start < place.byte && place.byte < run.end);
        around.map(|(_, style)| style.clone())
    }

    /// Returns whether all letters of a part have a style, and there is one.
    pub fn is_marked(&self, range: Range<usize>, mark: &Mark) -> bool {
        let mut styles = self.styles_in(&range).peekable();
        styles.peek().is_some() && styles.all(|style| style.has(mark))
    }

    /// Returns what the line of a place is.
    pub fn kind_at(&self, at: usize) -> LineKind {
        self.lines[self.place_of(at).line].kind
    }

    /// Makes the lines of a part headings, items or what else a line may be.
    pub fn set_kind(&mut self, range: Range<usize>, kind: LineKind) {
        self.change_lines(self.lines_in(&range), |line| line.become_a(kind));
    }
}
