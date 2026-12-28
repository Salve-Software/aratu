//! The letters of a line in Markdown, which are read once from the first to the last.

mod links;
mod runs;

use std::collections::HashMap;
use std::rc::Rc;

use crate::addresses::{address_in, begins_with_address};
use crate::html::tokens::{Token, tag_at};
use crate::line::Line;
use crate::mark::{Mark, Style};
use links::{address_at, address_in_brackets, written_at};
use runs::{MARKS, OfEachMark, Run, SIGNS, pair};

pub(super) const STANDS_FOR: &str = "mention:";

const MOST_TAGS: usize = 32;

#[derive(Default)]
struct Node {
    letters: String,
    style: Style,
    ended: OfEachMark,
    begun: OfEachMark,
}

struct Bracket {
    node: usize,
    runs_before: usize,
}

#[derive(Default)]
struct Reader {
    nodes: Vec<Node>,
    runs: Vec<Run>,
    brackets: Vec<Bracket>,
    tags: Vec<Mark>,
    last_ticks: HashMap<usize, usize>,
    may_grow: bool,
}

fn may_be_a_sign(letter: char) -> bool {
    SIGNS.contains(&letter) || matches!(letter, '\\' | '&' | '`' | '<' | '[' | ']' | 'h')
}

fn count_of(letter: char, text: &str) -> usize {
    text.len() - text.trim_start_matches(letter).len()
}

impl Reader {
    fn push(&mut self, letters: &str) {
        let mut style = Style::default();
        for mark in &self.tags {
            style.set(mark, true);
        }
        let last = self.nodes.last_mut();
        match last.filter(|last| self.may_grow && last.style == style) {
            Some(last) => last.letters.push_str(letters),
            None => self.nodes.push(Node {
                letters: letters.to_owned(),
                style,
                ..Node::default()
            }),
        }
        self.may_grow = true;
    }

    fn push_apart(&mut self, sign: &str) -> usize {
        self.may_grow = false;
        self.push(sign);
        self.may_grow = false;
        self.nodes.len() - 1
    }

    fn push_marked(&mut self, letters: &str, mark: Mark) {
        self.tags.push(mark);
        self.push(letters);
        self.tags.pop();
    }

    fn read(&mut self, text: &str) {
        let (mut rest, mut before) = (text, None);
        while let Some(letter) = rest.chars().next() {
            let taken = self.read_sign(letter, before, rest).unwrap_or_else(|| {
                let first = letter.len_utf8();
                let more = rest[first..].find(may_be_a_sign);
                let taken = more.map_or(rest.len(), |more| first + more);
                self.push(&rest[..taken]);
                taken
            });
            before = rest[..taken].chars().next_back();
            rest = &rest[taken..];
        }
    }

    fn read_sign(&mut self, letter: char, before: Option<char>, rest: &str) -> Option<usize> {
        if let Some(sign) = SIGNS.iter().position(|sign| *sign == letter) {
            let length = count_of(letter, rest);
            let sides = [before, rest[length..].chars().next()];
            let node = self.push_apart(&rest[..length]);
            self.runs.push(Run::new([node, sign, length], sides));
            return Some(length);
        }
        match letter {
            '\\' | '&' => {
                let (letter, taken) = written_at(rest)?;
                self.push(letter.encode_utf8(&mut [0; 4]));
                Some(taken)
            }
            '`' => Some(self.read_code(rest)),
            '<' => match address_in_brackets(rest) {
                Some((words, address)) => {
                    self.push_marked(words, Mark::link(&address));
                    Some(words.len() + 2)
                }
                None => self.read_tag(rest),
            },
            '[' => {
                let (node, runs_before) = (self.push_apart("["), self.runs.len());
                self.brackets.push(Bracket { node, runs_before });
                Some(1)
            }
            ']' => self.read_link(rest),
            'h' => self.read_address(before, rest),
            _ => None,
        }
    }

    fn read_code(&mut self, rest: &str) -> usize {
        let ticks = count_of('`', rest);
        let Some(code) = self.code_after(&rest[ticks..], ticks) else {
            self.push(&rest[..ticks]);
            return ticks;
        };
        let is_padded = code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
        let inside = if is_padded {
            &code[1..code.len() - 1]
        } else {
            code
        };
        self.push_marked(inside, Mark::Code);
        2 * ticks + code.len()
    }

    // It is known from the first of them how much of the line comes after the last of each length.
    fn code_after<'a>(&mut self, inside: &'a str, ticks: usize) -> Option<&'a str> {
        if self.last_ticks.is_empty() {
            let mut rest = inside;
            while let Some(at) = rest.find('`') {
                let count = count_of('`', &rest[at..]);
                rest = &rest[at + count..];
                self.last_ticks.insert(count, rest.len());
            }
        }
        let last = self.last_ticks.get(&ticks)?;
        let mut from = 0;
        while inside.len() - from > *last {
            let start = from + inside[from..].find('`')?;
            let count = count_of('`', &inside[start..]);
            if count == ticks {
                return Some(&inside[..start]);
            }
            from = start + count;
        }
        None
    }

    fn read_tag(&mut self, rest: &str) -> Option<usize> {
        let (token, taken) = tag_at(rest)?;
        let (name, mark) = match &token {
            Token::Open(tag) => (&tag.name, Mark::of_tag(tag)),
            Token::Close(name) => (name, Mark::of_name(name)),
            Token::Letters(_) => return None,
        };
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
        match (&token, mark) {
            (_, None) if !name.chars().all(is_name) => return None,
            (_, None) => self.push(&rest[..taken]),
            (Token::Open(_), Some(_)) if self.tags.len() == MOST_TAGS => return None,
            (Token::Open(_), Some(mark)) => self.tags.push(mark),
            (_, Some(mark)) => {
                let own = self.tags.iter().rposition(|open| open.is_like(&mark))?;
                self.tags.remove(own);
            }
        }
        Some(taken)
    }

    fn read_address(&mut self, before: Option<char>, rest: &str) -> Option<usize> {
        let is_start = before.is_none_or(|last| last.is_whitespace() || "*_~=(".contains(last));
        let is_in_link = self.tags.iter().any(|tag| tag.is_like(&Mark::link("")));
        let may_be_in_one = is_in_link || !self.brackets.is_empty();
        if !is_start || may_be_in_one || !begins_with_address(rest) {
            return None;
        }
        let end = rest.find(|letter: char| letter.is_whitespace() || letter == '<');
        let address = &rest[address_in(&rest[..end.unwrap_or(rest.len())])?];
        self.push_marked(address, Mark::link(address));
        Some(address.len())
    }

    // There is no link in the words of another one, so none begins at a bracket before this one.
    fn read_link(&mut self, rest: &str) -> Option<usize> {
        let bracket = self.brackets.pop()?;
        let (address, taken) = address_at(&rest[1..])?;
        self.brackets.clear();
        self.end_styles(bracket.runs_before);
        let (link, stands_for) = match address.strip_prefix(STANDS_FOR) {
            Some(id) => (None, Some(Rc::from(id))),
            None => (Some(Rc::from(address.as_str())), None),
        };
        self.nodes[bracket.node].letters.clear();
        let mut inside = self.nodes[bracket.node + 1..].iter();
        if inside.all(|node| node.letters.is_empty()) {
            self.push(&address);
        }
        for node in &mut self.nodes[bracket.node + 1..] {
            node.style.link.clone_from(&link);
            node.style.stands_for.clone_from(&stands_for);
        }
        Some(1 + taken)
    }

    fn end_styles(&mut self, from: usize) {
        pair(&mut self.runs[from..]);
        for run in self.runs.drain(from..) {
            let node = &mut self.nodes[run.node];
            node.letters.truncate(run.left);
            (node.ended, node.begun) = (run.ended, run.begun);
        }
    }

    fn finish(mut self, line: &mut Line) {
        self.end_styles(0);
        let mut within = OfEachMark::default();
        for mut node in self.nodes {
            for (at, mark) in MARKS.iter().enumerate() {
                within[at] -= node.ended[at];
                if within[at] > 0 {
                    node.style.set(mark, true);
                }
                within[at] += node.begun[at];
            }
            line.push(&node.letters, &node.style);
        }
    }
}

pub(super) fn read_letters(text: &str, line: &mut Line) {
    let mut reader = Reader::default();
    reader.read(text);
    reader.finish(line);
}
