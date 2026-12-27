use std::borrow::Cow;
use std::ops::Range;

use aratu_scene::{RareVec, Rgba};

use crate::icons::Icon;
use crate::lines::Lines;
use crate::lines::placement::RowAlignment;
use crate::row_box::RowBox;
use crate::spans::Span;
use crate::style::{Align, TextStyle};
use crate::words::StyleRun;

/// A caret position. At a row break, `upstream` means the end of the row before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub byte: usize,
    pub upstream: bool,
}

impl From<usize> for Position {
    fn from(byte: usize) -> Self {
        Self {
            byte,
            upstream: false,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Content {
    pub(crate) text: Cow<'static, str>,
    pub(crate) style: TextStyle,
    pub(crate) icon: Option<Icon>,
    pub(crate) spans: RareVec<(usize, Span)>,
    pub(crate) font_style: u16,
    pub(crate) tracking: f32,
    pub(crate) style_runs: RareVec<StyleRun>,
    pub(crate) is_mirrored: bool,
}

/// A text already laid out, which can be measured and emitted without laying it out again.
#[derive(Clone)]
pub struct Paragraph {
    pub(crate) content: Content,
    pub(crate) width: Option<f32>,
    pub(crate) lines: Lines,
    pub(crate) row_box: RowBox,
    pub(crate) change: Change,
}

/// The rows of a paragraph that changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    #[default]
    None,
    Rows(Range<usize>),
    All,
}

impl Change {
    pub(crate) fn merge(&mut self, next: Self) {
        *self = match (std::mem::take(self), next) {
            (Self::None, change) | (change, Self::None) => change,
            (Self::Rows(rows), Self::Rows(more)) => {
                Self::Rows(rows.start.min(more.start)..rows.end.max(more.end))
            }
            _ => Self::All,
        };
    }
}

impl Paragraph {
    /// Creates an empty paragraph.
    pub fn new(style: TextStyle) -> Self {
        Self {
            content: Content {
                text: Cow::Borrowed(""),
                style,
                icon: None,
                spans: RareVec::default(),
                font_style: 0,
                tracking: 0.0,
                style_runs: RareVec::default(),
                is_mirrored: false,
            },
            width: None,
            lines: Lines::default(),
            row_box: RowBox::default(),
            change: Change::All,
        }
    }

    /// Becomes the same as another, in the memory that it has already.
    pub fn copy_from(&mut self, other: &Self) {
        self.content.clone_from(&other.content);
        self.lines.copy_from(&other.lines);
        (self.width, self.row_box, self.change) = (other.width, other.row_box, Change::All);
    }

    /// Returns the text, which is empty when there is an icon in its place.
    pub fn text(&self) -> &str {
        match self.content.icon {
            Some(_) => "",
            None => &self.content.text,
        }
    }

    pub fn has_spans(&self) -> bool {
        !self.content.spans.is_empty()
    }

    pub fn icon(&self) -> Option<Icon> {
        self.content.icon
    }

    /// Says whether what is laid out from now on stands in what runs from right to left.
    pub fn set_mirrored(&mut self, is_mirrored: bool) {
        self.content.is_mirrored = is_mirrored;
    }

    /// Returns the rows that changed since the last call. A new width alone does not count.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.change)
    }

    /// Returns the width the rows are aligned in, or `None` when they all start at the left.
    pub fn alignment_width(&self) -> Option<f32> {
        let style = &self.content.style;
        let from_right = self.content.is_mirrored || self.lines.has_rtl();
        let from_left = style.align == Align::Start && !from_right;
        self.width.filter(|_| style.justifies || !from_left)
    }

    pub(crate) fn alignment(&self) -> RowAlignment {
        RowAlignment {
            align: self.content.style.align,
            width: self.width,
            is_mirrored: self.content.is_mirrored,
        }
    }

    /// Returns the font size in points.
    pub fn font_size(&self) -> f32 {
        self.content.style.size
    }

    pub fn style(&self) -> TextStyle {
        self.content.style
    }

    /// Returns the height of a row in points.
    pub fn line_height(&self) -> f32 {
        self.row_box.height
    }

    /// Returns how far letters go over the first row and under the last one, in points: nowhere, but
    /// where a `line_height` is less than the font is tall.
    pub fn overhang(&self) -> [f32; 2] {
        self.row_box.overhang.map(f32::from)
    }

    /// Returns the distance from the top to the first baseline, in points.
    pub fn baseline(&self) -> f32 {
        self.row_box.baseline
    }

    /// Returns the distance from the top of a box of this height to the first row in it.
    pub fn top_in(&self, height: f32) -> f32 {
        let (_, own) = self.extent();
        (height - own).max(0.0) * self.content.style.vertical_align.part_before()
    }

    /// Returns the number of rows.
    pub fn rows(&self) -> usize {
        self.lines.rows()
    }

    /// Returns whether the line that a caret is in runs from right to left.
    pub fn runs_from_right_at(&self, at: Position) -> bool {
        self.lines.runs_from_right_at(at)
    }

    /// Returns the byte that a row begins with.
    pub fn start_of_row(&self, row: usize) -> usize {
        self.lines.start_of_row(row)
    }

    /// Returns how many bytes of the text are shown, if `max_lines` cuts it.
    pub fn cut_at(&self) -> Option<usize> {
        let end = self.lines.end_of_rows();
        let rest = self.text().get(end..).unwrap_or_default();
        let is_cut = rest.contains(|letter: char| !letter.is_whitespace());
        is_cut.then_some(end)
    }

    pub fn color(&self) -> Rgba {
        self.content.style.color
    }

    /// Returns the width of the widest word, the least that breaks no word.
    pub fn min_width(&self) -> f32 {
        self.lines.widest_word()
    }

    pub fn extent(&self) -> (f32, f32) {
        let height = self.lines.rows() as f32 * self.line_height();
        (self.lines.width(), height)
    }

    /// Returns the bytes that its text and its layout take in the heap.
    pub fn heap_size(&self) -> usize {
        let text = match &self.content.text {
            Cow::Owned(text) => text.capacity(),
            Cow::Borrowed(_) => 0,
        };
        text + self.lines.heap_size()
    }
}
