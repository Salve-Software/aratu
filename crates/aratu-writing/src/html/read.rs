//! Reads a page, as other apps put it on the clipboard: its lines, its lists and the styles of its letters.

use super::css::Looks;
use super::tokens::{Tag, Token, tokens};
use crate::RichText;
use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};

const NO_BREAK: char = '\u{a0}';

const MOST_OPEN_TAGS: usize = 512;

struct Open {
    name: String,
    looks: Looks,
    kind: Option<LineKind>,
    lines_before: usize,
    is_in_a_heading: bool,
}

#[derive(Default)]
struct Reader {
    open: Vec<Open>,
    lines: Vec<Line>,
    line: Option<Line>,
    blank: Option<Style>,
    is_after_pre: bool,
}

fn heading(name: &str) -> Option<LineKind> {
    let level = name.strip_prefix('h')?.parse().ok()?;
    (1..=6).contains(&level).then_some(LineKind::Heading(level))
}

fn is_list(name: &str) -> bool {
    matches!(name, "ul" | "ol" | "menu")
}

fn has_no_end(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "col" | "embed" | "hr" | "img" | "link" | "meta" | "source" | "wbr"
    )
}

fn is_block(name: &str) -> bool {
    let of_text = matches!(
        name,
        "p" | "div" | "li" | "blockquote" | "pre" | "hr" | "tr"
    );
    let of_a_page = matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "body"
            | "dd"
            | "dl"
            | "dt"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "header"
            | "main"
            | "nav"
            | "section"
            | "table"
    );
    of_text || of_a_page || is_list(name) || heading(name).is_some()
}

impl Reader {
    fn read(mut self, page: &str) -> RichText {
        for token in tokens(page) {
            let is_after_pre = std::mem::take(&mut self.is_after_pre);
            match token {
                Token::Letters(letters) => {
                    let first = letters.strip_prefix("\r\n").or(letters.strip_prefix('\n'));
                    self.write(first.filter(|_| is_after_pre).unwrap_or(&letters));
                }
                Token::Open(tag) => self.begin(tag),
                Token::Close(name) => self.end(&name),
            }
        }
        while !self.open.is_empty() {
            self.end_last();
        }
        self.end_line();
        if self.lines.is_empty() {
            RichText::default()
        } else {
            RichText::of(self.lines)
        }
    }

    fn looks(&self) -> Looks {
        let around = self.open.last();
        around.map_or_else(Looks::default, |open| open.looks.clone())
    }

    fn begin(&mut self, tag: Tag<'_>) {
        let name = tag.name.as_str();
        match name {
            "br" => return self.break_line(),
            "input" => return self.check(&tag),
            "td" | "th" => self.begin_cell(),
            "p" | "li" => self.end_open(name),
            _ => {}
        }
        if is_block(name) {
            self.end_line();
        }
        if has_no_end(name) || self.open.len() == MOST_OPEN_TAGS {
            return;
        }
        let kind = self.kind_of(&tag);
        let mut looks = self.looks();
        if let Some(mark) = Mark::of_tag(&tag) {
            looks.letters.set(&mark, true);
        }
        if tag.attribute("data-type").as_deref() == Some("mention")
            && let Some(id) = tag.attribute("data-id")
        {
            looks.letters = Style::standing_for(&id);
        }
        looks.keeps_blanks |= name == "pre";
        let is_in_one = self.open.last().is_some_and(|open| open.is_in_a_heading);
        let is_in_a_heading = is_in_one || heading(name).is_some();
        if let Some(css) = tag.attribute("style") {
            looks.read(&css, is_in_a_heading);
        }
        self.is_after_pre = name == "pre";
        self.open.push(Open {
            name: tag.name,
            looks,
            kind,
            lines_before: self.lines.len(),
            is_in_a_heading,
        });
    }

    fn kind_of(&self, tag: &Tag<'_>) -> Option<LineKind> {
        let checked = || {
            let said = ["aria-checked", "data-checked"].map(|name| tag.attribute(name));
            said.into_iter().flatten().next()
        };
        match tag.name.as_str() {
            "blockquote" => Some(LineKind::Quote),
            "pre" => Some(LineKind::Code),
            "li" => Some(if let Some(said) = checked() {
                LineKind::Check(said == "true")
            } else if self.lists().last() == Some("ol") {
                LineKind::Number
            } else {
                LineKind::Bullet
            }),
            name => heading(name),
        }
    }

    fn lists(&self) -> impl DoubleEndedIterator<Item = &str> {
        let names = self.open.iter().map(|open| open.name.as_str());
        names.filter(|name| is_list(name))
    }

    fn check(&mut self, tag: &Tag<'_>) {
        let is_box = tag.attribute("type").as_deref() == Some("checkbox");
        let item = self.open.iter_mut().rfind(|open| open.name == "li");
        if let Some(item) = item.filter(|_| is_box) {
            item.kind = Some(LineKind::Check(tag.attribute("checked").is_some()));
        }
    }

    // An item or a paragraph ends where the next one begins, if nobody said so.
    fn end_open(&mut self, name: &str) {
        let around = self.open.iter().rposition(|open| is_block(&open.name));
        let is_one = around.is_some_and(|at| self.open[at].name == name);
        if is_one {
            self.end(name);
        }
    }

    fn end(&mut self, name: &str) {
        if let Some(at) = self.open.iter().rposition(|open| open.name == name) {
            while self.open.len() > at {
                self.end_last();
            }
        }
    }

    fn end_last(&mut self) {
        let Some(open) = self.open.last() else { return };
        let (is_block, before) = (is_block(&open.name), open.lines_before);
        let is_item = open.name == "li";
        if is_block {
            self.end_line();
        }
        if is_item && self.lines.len() == before {
            self.break_line();
        }
        self.open.pop();
    }

    // The first line of an item is one, and what else is in it stands below.
    fn new_line(&self) -> Line {
        let kinds = self
            .open
            .iter()
            .rev()
            .filter_map(|open| Some((open, open.kind?)));
        let around = kinds.map(|(open, kind)| {
            let has_begun = kind.is_item() && self.lines.len() > open.lines_before;
            if has_begun { LineKind::Plain } else { kind }
        });
        let kind = around.into_iter().next().unwrap_or_default();
        let level = if kind.is_item() {
            self.lists().count().saturating_sub(1)
        } else {
            0
        };
        Line::new(kind, u8::try_from(level).unwrap_or(u8::MAX))
    }

    fn end_line(&mut self) {
        self.blank = None;
        self.lines.extend(self.line.take());
    }

    fn break_line(&mut self) {
        let line = self.line.take().unwrap_or_else(|| self.new_line());
        self.lines.push(line);
        self.blank = None;
    }

    fn begin_cell(&mut self) {
        if let Some(line) = &mut self.line {
            line.push("\t", &Style::PLAIN);
            self.blank = None;
        }
    }

    fn push(&mut self, letters: &str, style: &Style) {
        let mut line = self.line.take().unwrap_or_else(|| self.new_line());
        if let Some(blank) = self.blank.take() {
            line.push(" ", &blank);
        }
        line.push(letters, style);
        self.line = Some(line);
    }

    fn write(&mut self, letters: &str) {
        let Looks {
            letters: style,
            keeps_blanks,
        } = self.looks();
        if keeps_blanks {
            for (at, letters) in letters.split('\n').enumerate() {
                if at > 0 {
                    self.break_line();
                }
                let letters = letters.trim_end_matches('\r');
                if !letters.is_empty() {
                    self.push(letters, &style);
                }
            }
            return;
        }
        if !letters.is_empty() && letters.chars().all(|letter| letter == NO_BREAK) {
            let blank = if self.line.is_some() { " " } else { "" };
            return self.push(blank, &style);
        }
        let is_blank = |letter: char| letter.is_ascii_whitespace();
        for part in letters.split_inclusive(is_blank) {
            let word = part.trim_end_matches(is_blank);
            if !word.is_empty() {
                self.push(word, &style);
            }
            if word.len() < part.len() && self.line.is_some() {
                self.blank.get_or_insert_with(|| style.clone());
            }
        }
    }
}

impl RichText {
    /// Reads HTML, as of a mail or of what somebody copies: its paragraphs, headings, lists, quotes,
    /// links and what is bold, italic or struck. What else a page has, as its colors, is left out.
    pub fn from_html(page: &str) -> Self {
        Reader::default().read(page)
    }
}
