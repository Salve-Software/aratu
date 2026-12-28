//! Writes a text as HTML, which is read again as the same text.

use std::fmt::Write;
use std::rc::Rc;

use crate::RichText;
use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};

const TAGS: [(Mark, &str); 6] = [
    (Mark::Bold, "b"),
    (Mark::Italic, "i"),
    (Mark::Underline, "u"),
    (Mark::Strike, "s"),
    (Mark::Highlight, "mark"),
    (Mark::Code, "code"),
];

const KEEPS_BLANKS: &str = " style=\"white-space: pre-wrap\"";

fn escape(letters: &str, out: &mut String) {
    for letter in letters.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(letter),
        }
    }
}

// A site that shows the text of somebody else would run it.
fn is_script(address: &str) -> bool {
    let letters = address.chars().filter(|letter| *letter > ' ');
    let scheme = letters.take_while(|letter| *letter != ':');
    let scheme: String = scheme.flat_map(char::to_lowercase).collect();
    matches!(scheme.as_str(), "javascript" | "vbscript" | "data")
}

fn begin_link(style: &Style, out: &mut String) -> &'static str {
    let link = style.link.as_ref().filter(|address| !is_script(address));
    let (begin, told, end) = match (&style.stands_for, link) {
        (Some(id), _) => ("<span data-type=\"mention\" data-id=\"", id, "</span>"),
        (None, Some(address)) => ("<a href=\"", address, "</a>"),
        (None, None) => return "",
    };
    out.push_str(begin);
    escape(told, out);
    out.push_str("\">");
    end
}

fn write_letters(line: &Line, out: &mut String) {
    let runs: Vec<_> = line.runs().collect();
    for linked in runs.chunk_by(|(_, one), (_, next)| one.links_on_with(next)) {
        let end = begin_link(linked[0].1, out);
        for (bytes, style) in linked {
            let tags = TAGS.iter().filter(|(mark, _)| style.has(mark));
            for (_, tag) in tags.clone() {
                let _ = write!(out, "<{tag}>");
            }
            escape(&line.text[bytes.clone()], out);
            for (_, tag) in tags.rev() {
                let _ = write!(out, "</{tag}>");
            }
        }
        out.push_str(end);
    }
}

// A page shows one blank where there are several, and none at the ends.
fn blanks(line: &Line) -> &'static str {
    let is_blank = |letter: char| matches!(letter, ' ' | '\t' | '\u{a0}');
    let text = line.text.as_str();
    let is_kept = !text.starts_with(is_blank)
        && !text.ends_with(is_blank)
        && !text.contains("  ")
        && !text.contains(['\t', '\u{a0}']);
    if is_kept { "" } else { KEEPS_BLANKS }
}

fn write_words(line: &Line, out: &mut String) {
    if line.text.is_empty() {
        out.push_str("<br>");
    }
    write_letters(line, out);
}

fn write_block(name: &str, line: &Line, out: &mut String) {
    let _ = write!(out, "<{name}{}>", blanks(line));
    write_words(line, out);
    let _ = write!(out, "</{name}>");
}

fn write_code(lines: &[Rc<Line>], out: &mut String) {
    out.push_str("<pre><code>");
    for (at, line) in lines.iter().enumerate() {
        if at > 0 {
            out.push('\n');
        }
        escape(&line.text, out);
    }
    if lines.last().is_some_and(|last| last.text.is_empty()) {
        out.push('\n');
    }
    out.push_str("</code></pre>");
}

fn write_items(lines: &[Rc<Line>], out: &mut String) {
    let mut lists: Vec<&str> = Vec::new();
    for line in lines {
        let depth = usize::from(line.level) + 1;
        let name = if line.kind == LineKind::Number {
            "ol"
        } else {
            "ul"
        };
        let is_other = lists.get(depth - 1).is_some_and(|open| *open != name);
        let stays = if is_other { depth - 1 } else { depth };
        for list in lists.drain(stays.min(lists.len())..).rev() {
            let _ = write!(out, "</li></{list}>");
        }
        if lists.len() == depth {
            out.push_str("</li>");
        }
        while lists.len() < depth {
            let _ = write!(out, "<{name}>");
            lists.push(name);
            if lists.len() < depth {
                out.push_str("<li>");
            }
        }
        let _ = write!(out, "<li{}>", blanks(line));
        if let LineKind::Check(is_done) = line.kind {
            let checked = if is_done { " checked" } else { "" };
            let _ = write!(out, "<input type=\"checkbox\"{checked}>");
        }
        write_words(line, out);
    }
    for list in lists.iter().rev() {
        let _ = write!(out, "</li></{list}>");
    }
}

#[derive(PartialEq)]
enum Block {
    Items,
    Quote,
    Code,
    Other,
}

fn block_of(line: &Line) -> Block {
    match line.kind {
        LineKind::Quote => Block::Quote,
        LineKind::Code => Block::Code,
        kind if kind.is_item() => Block::Items,
        _ => Block::Other,
    }
}

impl RichText {
    /// Writes it as HTML, for a mail or a site. `from_html` reads it as it was. A link that would run a
    /// script is only its words.
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        let lines = self.lines();
        if let [words] = lines
            && words.kind == LineKind::Plain
        {
            let blanks = blanks(words);
            let [begin, end] = if blanks.is_empty() {
                [String::new(), String::new()]
            } else {
                [format!("<span{blanks}>"), "</span>".to_owned()]
            };
            out.push_str(&begin);
            write_letters(words, &mut out);
            out.push_str(&end);
            return out;
        }
        for block in lines.chunk_by(|one, next| block_of(one) == block_of(next)) {
            match block_of(&block[0]) {
                Block::Items => write_items(block, &mut out),
                Block::Code => write_code(block, &mut out),
                Block::Quote => {
                    out.push_str("<blockquote>");
                    for line in block {
                        write_block("p", line, &mut out);
                    }
                    out.push_str("</blockquote>");
                }
                Block::Other => {
                    for line in block {
                        match line.kind {
                            LineKind::Heading(level) => {
                                write_block(&format!("h{level}"), line, &mut out);
                            }
                            _ => write_block("p", line, &mut out),
                        }
                    }
                }
            }
        }
        out
    }
}
