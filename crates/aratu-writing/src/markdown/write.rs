//! Writes a text as Markdown, which is read again as the same text.

use std::fmt::Write;
use std::ops::Range;
use std::rc::Rc;

use super::inline::{STANDS_FOR, read_letters};
use super::{SHORTEST_FENCE, is_rule, item, kind_and_words};
use crate::RichText;
use crate::html::tokens::entity_at;
use crate::line::{Line, LineKind, Numbers};
use crate::mark::{Mark, Style};

const INDENT: &str = "    ";

// Those of the first list are easier to read, and in a few places, as inside of a word, they are letters.
const SIGNS: [(Mark, [&str; 2]); 5] = [
    (Mark::Bold, ["**", "**"]),
    (Mark::Italic, ["*", "*"]),
    (Mark::Strike, ["~~", "~~"]),
    (Mark::Highlight, ["==", "=="]),
    (Mark::Underline, ["<u>", "</u>"]),
];
const TAGS: [(Mark, [&str; 2]); 5] = [
    (Mark::Bold, ["<b>", "</b>"]),
    (Mark::Italic, ["<i>", "</i>"]),
    (Mark::Strike, ["<s>", "</s>"]),
    (Mark::Highlight, ["<mark>", "</mark>"]),
    (Mark::Underline, ["<u>", "</u>"]),
];

#[derive(Clone, Copy, PartialEq)]
enum Escaped {
    WhatBeginsSomething,
    EachSign,
}

fn looks_like_an_entity(after: &str) -> bool {
    let is_of_one = |letter: char| letter.is_ascii_alphanumeric() || letter == '#';
    let rest = after.trim_start_matches(is_of_one);
    rest.len() < after.len() && rest.starts_with(';')
}

fn begins_something(letter: char, before: &str, after: &str) -> bool {
    let next = after.chars().next();
    match letter {
        '`' => true,
        '\\' => next.is_none_or(|next| next.is_ascii_punctuation()),
        '&' => looks_like_an_entity(after),
        '<' => next.is_some_and(|next| next.is_ascii_alphabetic() || "/!?".contains(next)),
        ']' => next == Some('('),
        '~' => {
            let before = before.trim_end_matches('~').chars().next_back();
            let after = after.trim_start_matches('~').chars().next();
            let mut sides = [before, after].into_iter().flatten();
            sides.any(|side| !side.is_whitespace())
        }
        _ => false,
    }
}

fn is_sign(letter: char) -> bool {
    "\\`*_~=[]<&".contains(letter)
}

fn begins_an_address(letter: char, before: &str) -> bool {
    letter == ':' && (before.ends_with("http") || before.ends_with("https"))
}

fn escape(
    line: &str,
    letters: &Range<usize>,
    (escaped, is_linked): (Escaped, bool),
    out: &mut String,
) {
    for (at, letter) in line[letters.clone()].char_indices() {
        let (before, rest) = line.split_at(letters.start + at);
        let after = &rest[letter.len_utf8()..];
        let is_escaped = match (escaped, is_linked) {
            (Escaped::EachSign, _) => is_sign(letter),
            (Escaped::WhatBeginsSomething, true) if "[]".contains(letter) => true,
            (Escaped::WhatBeginsSomething, _) => begins_something(letter, before, after),
        };
        if is_escaped || !is_linked && begins_an_address(letter, before) {
            out.push('\\');
        }
        out.push(letter);
    }
}

fn write_code(letters: &str, out: &mut String) {
    let longest = letters.split(|letter| letter != '`').map(str::len).max();
    let ticks = "`".repeat(longest.unwrap_or(0) + 1);
    let is_at_an_end = letters.starts_with(['`', ' ']) || letters.ends_with(['`', ' ']);
    let is_padded = is_at_an_end && !letters.trim().is_empty();
    let pad = if is_padded { " " } else { "" };
    let _ = write!(out, "{ticks}{pad}{letters}{pad}{ticks}");
}

fn address_of(style: &Style) -> Option<String> {
    let stands_for = style
        .stands_for
        .as_ref()
        .map(|id| format!("{STANDS_FOR}{id}"));
    let address = stands_for.or_else(|| style.link.as_ref().map(Rc::to_string))?;
    let is_a_sign = |letter: char| letter.is_whitespace() || "()<\\".contains(letter);
    let mut entities = address.match_indices('&');
    let is_other = |(at, _): (usize, &str)| entity_at(&address[at..]).is_some();
    if !address.is_empty() && !address.contains(is_a_sign) && !entities.any(is_other) {
        return Some(address);
    }
    let mut between = String::from("<");
    for letter in address.chars() {
        if "<>\\&".contains(letter) {
            between.push('\\');
        }
        between.push(letter);
    }
    between.push('>');
    Some(between)
}

struct Writer<'a> {
    signs: &'a [(Mark, [&'static str; 2]); 5],
    escaped: Escaped,
    open: Vec<usize>,
    out: String,
}

impl Writer<'_> {
    fn go_to(&mut self, style: Option<&Style>, goes_on: impl Fn(&Mark) -> usize) {
        let has = |at: &usize| style.is_some_and(|style| style.has(&self.signs[*at].0));
        let stays = self.open.iter().take_while(|at| has(at)).count();
        let begin: Vec<usize> = (0..self.signs.len())
            .filter(|at| has(at) && !self.open[..stays].contains(at))
            .collect();
        for at in self.open.drain(stays..).rev() {
            self.out.push_str(self.signs[at].1[1]);
        }
        let mut begin = begin;
        begin.sort_by_key(|at| std::cmp::Reverse(goes_on(&self.signs[*at].0)));
        for at in begin {
            self.out.push_str(self.signs[at].1[0]);
            self.open.push(at);
        }
    }

    fn write(mut self, line: &Line) -> String {
        let runs: Vec<_> = line.runs().collect();
        let address = |at: usize| runs.get(at).and_then(|(_, style)| address_of(style));
        for (at, (bytes, style)) in runs.iter().enumerate() {
            let is_new_link = at == 0 || !runs[at - 1].1.links_on_with(style);
            if at > 0
                && is_new_link
                && let Some(address) = address(at - 1)
            {
                self.go_to(None, |_| 0);
                let _ = write!(self.out, "]({address})");
            }
            if is_new_link && address(at).is_some() {
                self.go_to(None, |_| 0);
                self.out.push('[');
            }
            let goes_on = |mark: &Mark| {
                let after = runs[at..].iter();
                after
                    .take_while(|(_, next)| next.has(mark) && links_of(next) == links_of(style))
                    .count()
            };
            self.go_to(Some(style), goes_on);
            if style.has(&Mark::Code) {
                write_code(&line.text[bytes.clone()], &mut self.out);
            } else {
                let how = (self.escaped, address(at).is_some());
                escape(&line.text, bytes, how, &mut self.out);
            }
        }
        self.go_to(None, |_| 0);
        if let Some(address) = runs.len().checked_sub(1).and_then(address) {
            let _ = write!(self.out, "]({address})");
        }
        self.out
    }
}

type Links<'a> = (Option<&'a Rc<str>>, Option<&'a Rc<str>>);

fn links_of(style: &Style) -> Links<'_> {
    (style.link.as_ref(), style.stands_for.as_ref())
}

// A blank at an end would be lost, and the first letters may be those of an item, or of a heading.
fn keep_ends(mut words: String, kind: LineKind) -> String {
    if matches!(kind, LineKind::Heading(_)) {
        let before = words.trim_end_matches('#');
        if before.len() < words.len() && (before.is_empty() || before.ends_with(' ')) {
            words.insert(words.len() - 1, '\\');
        }
    }
    if words.ends_with([' ', '\t']) {
        let last = words.pop().unwrap_or(' ');
        let _ = write!(words, "&#{};", u32::from(last));
    }
    if words.starts_with([' ', '\t']) {
        let first = words.remove(0);
        words.insert_str(0, &format!("&#{};", u32::from(first)));
    }
    let is_no_bullet = || {
        let line = format!("- {words}");
        is_rule(&line) || !matches!(item(&line), Some((LineKind::Bullet, _)))
    };
    let begins_a_line = kind_and_words(&words).0 != LineKind::Plain;
    if begins_a_line || kind == LineKind::Bullet && is_no_bullet() {
        let after_digits = words.trim_start_matches(|letter: char| letter.is_ascii_digit());
        words.insert(words.len() - after_digits.len(), '\\');
    }
    words
}

// With as few signs as others read it right, or else with all that this reads right.
fn words_of(line: &Line) -> String {
    let line = &line.without_marked_blanks();
    let write = |signs, escaped| {
        let writer = Writer {
            signs,
            escaped,
            open: Vec::new(),
            out: String::new(),
        };
        keep_ends(writer.write(line), line.kind)
    };
    let is_read_as_it_was = |words: &String| {
        let mut read = Line::new(line.kind, line.level);
        read_letters(words, &mut read);
        read == *line
    };
    [Escaped::WhatBeginsSomething, Escaped::EachSign]
        .into_iter()
        .map(|escaped| write(&SIGNS, escaped))
        .find(is_read_as_it_was)
        .unwrap_or_else(|| write(&TAGS, Escaped::EachSign))
}

fn between(last: &Line, next: &Line) -> &'static str {
    let ends_a_block = last.kind.is_item() || last.kind == LineKind::Quote;
    let has_words = !last.text.is_empty() && !next.text.is_empty();
    match (last.kind, next.kind) {
        (_, LineKind::Plain) if ends_a_block => "\n\n",
        (LineKind::Plain, LineKind::Plain) | (LineKind::Quote, LineKind::Quote) if has_words => {
            "  \n"
        }
        _ => "\n",
    }
}

fn write_code_lines(lines: &[Rc<Line>], out: &mut String) {
    let ticks_of = |line: &Rc<Line>| {
        let start = line.text.trim_start();
        start.len() - start.trim_start_matches('`').len()
    };
    let most = lines.iter().map(ticks_of).max().unwrap_or(0);
    let fence = "`".repeat((most + 1).max(SHORTEST_FENCE));
    out.push_str(&fence);
    for line in lines {
        out.push('\n');
        out.push_str(&line.text);
    }
    out.push('\n');
    out.push_str(&fence);
}

fn write_line(line: &Line, number: Option<usize>, out: &mut String) {
    out.push_str(&INDENT.repeat(usize::from(line.level)));
    match (line.kind, number) {
        (LineKind::Heading(level), _) => {
            out.push_str(&"#".repeat(usize::from(level)));
            out.push(' ');
        }
        (LineKind::Number, number) => {
            let _ = write!(out, "{}. ", number.unwrap_or(1));
        }
        (LineKind::Bullet, _) => out.push_str("- "),
        (LineKind::Check(true), _) => out.push_str("- [x] "),
        (LineKind::Check(false), _) => out.push_str("- [ ] "),
        (LineKind::Quote, _) => out.push_str("> "),
        (LineKind::Plain | LineKind::Code, _) => {}
    }
    out.push_str(&words_of(line));
}

impl RichText {
    /// Writes it as Markdown, with `<u>` for a line under letters, which Markdown has no sign for.
    /// `from_markdown` reads it as it was.
    pub fn to_markdown(&self) -> String {
        let (mut out, mut numbers) = (String::new(), Numbers::default());
        let is_code = |line: &Rc<Line>| line.kind == LineKind::Code;
        let mut last: Option<&Rc<Line>> = None;
        for block in self
            .lines()
            .chunk_by(|one, next| is_code(one) == is_code(next))
        {
            for (at, line) in block.iter().enumerate() {
                let number = numbers.of(line);
                if is_code(line) && at > 0 {
                    continue;
                }
                out.push_str(last.map_or("", |last| between(last, line)));
                if is_code(line) {
                    write_code_lines(block, &mut out);
                } else {
                    write_line(line, number, &mut out);
                }
                last = Some(line);
            }
        }
        out
    }
}
