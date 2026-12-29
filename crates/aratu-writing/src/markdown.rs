//! Markdown, for a text that is kept, sent or read elsewhere.

mod inline;
mod write;

use crate::RichText;
use crate::line::{Line, LineKind};
use crate::mark::Style;
use inline::read_letters;

const SHORTEST_FENCE: usize = 3;
const BLANKS: [char; 2] = [' ', '\t'];

#[derive(Default)]
struct Lists {
    indents: Vec<usize>,
}

impl Lists {
    fn level_of(&mut self, indent: usize) -> u8 {
        while self.indents.last().is_some_and(|last| *last >= indent) {
            self.indents.pop();
        }
        let level = u8::try_from(self.indents.len()).unwrap_or(u8::MAX);
        self.indents.push(indent);
        level
    }
}

fn indent_of(line: &str) -> usize {
    let blanks = line.chars().take_while(|letter| BLANKS.contains(letter));
    blanks.fold(0, |across, blank| match blank {
        '\t' => across / 4 * 4 + 4,
        _ => across + 1,
    })
}

fn after_marker<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(marker)?;
    (rest.is_empty() || rest.starts_with(BLANKS)).then(|| rest.get(1..).unwrap_or_default())
}

fn heading(line: &str) -> Option<(LineKind, &str)> {
    let signs = line.len() - line.trim_start_matches('#').len();
    let rest = after_marker(
        line,
        line.get(..signs).filter(|_| (1..=6).contains(&signs))?,
    )?;
    let words = rest.trim_end_matches(BLANKS);
    let without_end = words.trim_end_matches('#');
    let is_closed = without_end.is_empty() || without_end.ends_with(' ');
    let words = if is_closed {
        without_end.trim_end_matches(BLANKS)
    } else {
        words
    };
    Some((LineKind::Heading(signs as u8), words))
}

fn item(line: &str) -> Option<(LineKind, &str)> {
    let dotted = ["-", "*", "+"]
        .into_iter()
        .find_map(|sign| after_marker(line, sign));
    if let Some(rest) = dotted {
        let boxes = [("[ ]", false), ("[x]", true), ("[X]", true)];
        let check = boxes.into_iter().find_map(|(sign, is_done)| {
            Some((LineKind::Check(is_done), after_marker(rest, sign)?))
        });
        return check.or(Some((LineKind::Bullet, rest)));
    }
    let digits = line.len()
        - line
            .trim_start_matches(|letter: char| letter.is_ascii_digit())
            .len();
    let after = line.get(digits..).filter(|_| (1..=9).contains(&digits))?;
    let rest = [".", ")"]
        .into_iter()
        .find_map(|sign| after_marker(after, sign))?;
    Some((LineKind::Number, rest))
}

// What follows a sign of its own is not a fence: a line may begin with code between backquotes.
fn fence(line: &str) -> Option<usize> {
    let after = line.trim_start_matches('`');
    let ticks = line.len() - after.len();
    (ticks >= SHORTEST_FENCE && !after.contains('`')).then_some(ticks)
}

// A line across the page, as `---`, for which there is no kind. It is no item, as `* * *` seems to be.
fn is_rule(line: &str) -> bool {
    let sign = line.chars().next().filter(|sign| "*-_".contains(*sign));
    let is_one = |letter: char| Some(letter) == sign || BLANKS.contains(&letter);
    let count = line.chars().filter(|letter| Some(*letter) == sign).count();
    count >= 3 && line.chars().all(is_one)
}

fn kind_and_words(line: &str) -> (LineKind, &str) {
    let quote = || {
        let rest = line.strip_prefix('>')?;
        Some((LineKind::Quote, rest.strip_prefix(' ').unwrap_or(rest)))
    };
    let item = || item(line).filter(|_| !is_rule(line));
    let known = heading(line).or_else(item).or_else(quote);
    known.unwrap_or((LineKind::Plain, line))
}

#[derive(Default)]
struct Reader {
    lines: Vec<Line>,
    lists: Lists,
    fence: Option<usize>,
    may_part: bool,
}

impl Reader {
    fn read(&mut self, written: &str) {
        let start = written.trim_start_matches(BLANKS);
        if let Some(open) = self.fence {
            let is_end = fence(start) == Some(start.len()) && start.len() >= open;
            if is_end {
                self.fence = None;
            } else {
                let mut line = Line::new(LineKind::Code, 0);
                line.push(written, &Style::PLAIN);
                self.lines.push(line);
            }
            return;
        }
        let may_part = std::mem::take(&mut self.may_part);
        self.fence = fence(start);
        if self.fence.is_some() || start.is_empty() && may_part {
            return;
        }
        let (kind, words) = kind_and_words(start);
        let level = if kind.is_item() {
            self.lists.level_of(indent_of(written))
        } else {
            self.lists = Lists::default();
            0
        };
        self.may_part = kind.is_item() || kind == LineKind::Quote;
        let mut line = Line::new(kind, level);
        read_letters(words.trim_end_matches(BLANKS), &mut line);
        self.lines.push(line);
    }
}

impl RichText {
    /// Reads Markdown: headings, lists, boxes, quotes, code, links and what is bold, italic, struck
    /// or marked. A line is a line, and what else there is, as a table, stays as it is written.
    pub fn from_markdown(text: &str) -> Self {
        let mut reader = Reader::default();
        for written in text.split('\n') {
            reader.read(written.trim_end_matches('\r'));
        }
        if reader.lines.is_empty() {
            return Self::default();
        }
        Self::of(reader.lines)
    }
}
