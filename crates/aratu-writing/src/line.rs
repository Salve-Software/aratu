//! A line of a text, with the styles of its letters.

use std::ops::Range;

use crate::mark::{Mark, Style};

pub(crate) const DEEPEST: u8 = 5;

/// What a line is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Plain,
    /// A heading, from the first level to the sixth.
    Heading(u8),
    /// An item with a dot.
    Bullet,
    /// An item with a number, which follows from the items before it.
    Number,
    /// An item with a box, and whether it is checked.
    Check(bool),
    Quote,
    Code,
}

impl LineKind {
    /// Whether the line is an item of a list.
    pub fn is_item(self) -> bool {
        matches!(self, Self::Bullet | Self::Number | Self::Check(_))
    }

    pub(crate) fn of_what_follows(self) -> Self {
        match self {
            Self::Heading(_) => Self::Plain,
            Self::Check(_) => Self::Check(false),
            other => other,
        }
    }

    pub(crate) fn of_what_goes_on(self) -> Self {
        match self {
            Self::Check(_) => Self::Check(false),
            other => other,
        }
    }

    pub(crate) fn is_like(self, other: Self) -> bool {
        self == other || matches!((self, other), (Self::Check(_), Self::Check(_)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub(crate) end: usize,
    pub(crate) style: Style,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Line {
    pub(crate) kind: LineKind,
    pub(crate) level: u8,
    pub(crate) text: String,
    runs: Vec<Run>,
}

impl Line {
    pub(crate) fn new(kind: LineKind, level: u8) -> Self {
        Self {
            kind,
            level: level.min(DEEPEST),
            ..Self::default()
        }
    }

    pub(crate) fn with_no_letters(&self) -> Self {
        Self::new(self.kind, self.level)
    }

    pub(crate) fn become_a(&mut self, kind: LineKind) {
        self.kind = kind;
        if !kind.is_item() {
            self.level = 0;
        }
        self.join_runs();
    }

    pub(crate) fn push(&mut self, text: &str, style: &Style) {
        let is_plain = self.runs.is_empty() && style.is_plain() || self.kind == LineKind::Code;
        if is_plain || text.is_empty() {
            return self.text.push_str(text);
        }
        self.cover();
        self.text.push_str(text);
        let end = self.text.len();
        let last = self.runs.last_mut();
        match last.filter(|last| last.style.goes_on_with(style)) {
            Some(last) => last.end = end,
            None => self.runs.push(Run {
                end,
                style: style.clone(),
            }),
        }
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = (Range<usize>, &Style)> {
        const PLAIN: &Style = &Style::PLAIN;
        let whole = self.runs.is_empty() && !self.text.is_empty();
        let whole = whole.then_some((0..self.text.len(), PLAIN));
        let mut from = 0;
        let runs = self.runs.iter().map(move |run| {
            let start = std::mem::replace(&mut from, run.end);
            (start..run.end, &run.style)
        });
        whole.into_iter().chain(runs)
    }

    pub(crate) fn style_before(&self, at: usize) -> Option<&Style> {
        let mut runs = self.runs();
        let found = runs.find(|(run, _)| at <= run.end);
        found.map(|(_, style)| style)
    }

    pub(crate) fn object_around(&self, at: usize) -> Option<Range<usize>> {
        let mut runs = self.runs();
        let around = runs.find(|(run, _)| run.start < at && at < run.end);
        around
            .filter(|(_, style)| style.stands_for.is_some())
            .map(|(run, _)| run)
    }

    pub(crate) fn part(&self, bytes: Range<usize>) -> Self {
        let mut part = Self::new(self.kind, self.level);
        part.text.push_str(&self.text[bytes.clone()]);
        let runs = self.runs.iter().map(|run| Run {
            end: run.end.clamp(bytes.start, bytes.end) - bytes.start,
            style: run.style.clone(),
        });
        part.runs.extend(runs);
        part.join_runs();
        part
    }

    pub(crate) fn append(&mut self, other: &Self) {
        if other.text.is_empty() {
            return;
        }
        self.cover();
        let before = self.text.len();
        self.text.push_str(&other.text);
        let runs = other.runs().map(|(run, style)| Run {
            end: before + run.end,
            style: style.clone(),
        });
        self.runs.extend(runs);
        self.join_runs();
    }

    pub(crate) fn change(&mut self, part: Range<usize>, change: impl Fn(&mut Style)) {
        self.change_parts(&[part], change);
    }

    fn change_parts(&mut self, sorted: &[Range<usize>], change: impl Fn(&mut Style)) {
        let mut parts = sorted.iter().peekable();
        let mut runs = Vec::with_capacity(self.runs.len() + 2 * sorted.len());
        for (run, style) in self.runs() {
            let mut from = run.start;
            while from < run.end {
                while parts.next_if(|part| part.end <= from).is_some() {}
                let mut style = style.clone();
                let end = match parts.peek() {
                    Some(part) if part.start <= from => {
                        change(&mut style);
                        part.end
                    }
                    Some(part) => part.start,
                    None => run.end,
                };
                from = end.min(run.end);
                runs.push(Run { end: from, style });
            }
        }
        self.runs = runs;
        self.join_runs();
    }

    // A blank is seen in no weight and no slant, so those that begin and end what has one lose it.
    pub(crate) fn without_marked_blanks(&self) -> Self {
        let mut line = self.clone();
        for mark in [Mark::Bold, Mark::Italic] {
            let mut stretches: Vec<Range<usize>> = Vec::new();
            for (run, _) in self.runs().filter(|(_, style)| style.has(&mark)) {
                match stretches.last_mut().filter(|last| last.end == run.start) {
                    Some(last) => last.end = run.end,
                    None => stretches.push(run),
                }
            }
            let blanks = stretches.into_iter().flat_map(|stretch| {
                let words = &self.text[stretch.clone()];
                let start = stretch.end - words.trim_start().len();
                let end = (stretch.start + words.trim_end().len()).max(start);
                [stretch.start..start, end..stretch.end]
            });
            let blanks: Vec<Range<usize>> = blanks.filter(|blank| !blank.is_empty()).collect();
            if !blanks.is_empty() {
                line.change_parts(&blanks, |style| style.set(&mark, false));
            }
        }
        line
    }

    fn cover(&mut self) {
        if self.runs.is_empty() && !self.text.is_empty() {
            self.runs.push(Run {
                end: self.text.len(),
                style: Style::default(),
            });
        }
    }

    // The letters of code have no styles.
    fn join_runs(&mut self) {
        if self.kind == LineKind::Code {
            return self.runs.clear();
        }
        let mut from = 0;
        self.runs
            .retain(|run| std::mem::replace(&mut from, run.end) < run.end);
        self.runs.dedup_by(|next, last| {
            let goes_on = last.style.goes_on_with(&next.style);
            if goes_on {
                last.end = next.end;
            }
            goes_on
        });
        if let [only] = self.runs.as_slice()
            && only.style.is_plain()
        {
            self.runs.clear();
        }
    }
}

#[derive(Default)]
pub(crate) struct Numbers {
    counts: Vec<usize>,
}

impl Numbers {
    pub(crate) fn of(&mut self, line: &Line) -> Option<usize> {
        let level = usize::from(line.level);
        self.counts.resize(level + 1, 0);
        let count = &mut self.counts[level];
        *count = if line.kind == LineKind::Number {
            *count + 1
        } else {
            0
        };
        (*count > 0).then_some(*count)
    }
}
