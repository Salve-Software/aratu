//! Random texts: kept as Markdown and HTML, and changed beside a simpler text of single letters.

mod bar;
mod changes;
mod field;
mod hostile;
mod html;
mod markdown;

use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};
use crate::text::RichText;

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end.max(1)
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }

    fn mark(&mut self) -> Mark {
        self.one_of(&[
            Mark::Bold,
            Mark::Italic,
            Mark::Underline,
            Mark::Strike,
            Mark::Highlight,
            Mark::Code,
            Mark::link("https://a.b/c"),
            Mark::link("a (b) <c>"),
            Mark::link("a?b=c&copy;=\\)"),
        ])
    }

    fn kind(&mut self) -> LineKind {
        self.one_of(&[
            LineKind::Plain,
            LineKind::Plain,
            LineKind::Heading(1),
            LineKind::Heading(3),
            LineKind::Bullet,
            LineKind::Number,
            LineKind::Check(false),
            LineKind::Check(true),
            LineKind::Quote,
            LineKind::Code,
        ])
    }

    fn letters(&mut self, most: usize) -> String {
        let parts = [
            "a",
            "b",
            "word",
            "é",
            "👍🏽",
            " ",
            " ",
            "*",
            "_",
            "**",
            "~~",
            "==",
            "`",
            "[",
            "]",
            "(",
            ")",
            "<",
            ">",
            "<b>",
            "&amp;",
            "&",
            "\\",
            "#",
            "-",
            "1.",
            "+",
            "!",
            "|",
            "\t",
            "[ ]",
            "אב",
            "\u{a0}",
            "\"",
            "<br>",
            "https://",
            "http://a.b",
        ];
        let count = self.below(most + 1);
        (0..count).map(|_| self.one_of(&parts)).collect()
    }

    fn style(&mut self) -> Style {
        let mut style = Style::default();
        for _ in 0..self.below(4) {
            style.set(&self.mark(), true);
        }
        style
    }

    // The level of an item is at most one more than that of the item before it.
    fn text(&mut self, most_lines: usize) -> RichText {
        let mut level = None;
        let lines = (0..=self.below(most_lines)).map(|_| {
            let kind = self.kind();
            let own = self.below(level.map_or(1, |last: usize| last + 2));
            level = kind.is_item().then_some(own);
            let mut line = Line::new(kind, level.unwrap_or(0) as u8);
            for _ in 0..self.below(5) {
                let style = if self.below(12) == 0 {
                    Style::standing_for("person 7")
                } else {
                    self.style()
                };
                line.push(&self.letters(3), &style);
            }
            line
        });
        RichText::of(lines.collect())
    }
}

type Runs = (LineKind, u8, Vec<(String, Style)>);

fn runs(text: &RichText) -> Vec<Runs> {
    let lines = text.lines().iter().map(|line| {
        let runs = line.runs();
        let runs = runs.map(|(bytes, style)| (line.text[bytes].to_owned(), style.clone()));
        (line.kind, line.level, runs.collect())
    });
    lines.collect()
}
