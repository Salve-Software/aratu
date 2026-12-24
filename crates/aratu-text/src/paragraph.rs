use std::ops::Range;

use aratu_scene::{Rect, Rgba};

use crate::icons::Icon;
use crate::lines::Lines;
use crate::lines::placement::RowAlignment;
use crate::spans::Spans;
use crate::style::{Align, TextStyle};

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

/// A text already laid out, which can be measured and emitted without laying it out again.
pub struct Paragraph {
    pub(crate) text: String,
    pub(crate) style: TextStyle,
    pub(crate) width: Option<f32>,
    pub(crate) icon: Option<Icon>,
    pub(crate) spans: Spans,
    pub(crate) lines: Lines,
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
            text: String::new(),
            style,
            width: None,
            icon: None,
            spans: Spans::default(),
            lines: Lines::default(),
            change: Change::All,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn has_spans(&self) -> bool {
        !self.spans.all.is_empty()
    }

    pub fn icon(&self) -> Option<Icon> {
        self.icon
    }

    /// Returns the rows that changed since the last call. A new width alone does not count.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.change)
    }

    pub(crate) fn wrap(&mut self) {
        if self.lines.wrap(self.width) {
            self.change = Change::All;
        }
    }

    /// Returns the width the rows are aligned in, or `None` when they all start at the left.
    pub fn alignment_width(&self) -> Option<f32> {
        let from_left = self.style.align == Align::Start && !self.lines.has_rtl();
        self.width.filter(|_| !from_left)
    }

    pub(crate) fn alignment(&self) -> RowAlignment {
        RowAlignment {
            align: self.style.align,
            width: self.width,
        }
    }

    /// Returns the font size in points.
    pub fn font_size(&self) -> f32 {
        self.style.size
    }

    pub fn style(&self) -> TextStyle {
        self.style
    }

    /// Returns the height of a row in points.
    pub fn line_height(&self) -> f32 {
        self.style.line_height
    }

    /// Returns the number of rows.
    pub fn rows(&self) -> usize {
        self.lines.rows()
    }

    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Sets the color of the glyphs emitted from now on.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    /// Returns the x, the top and the height of the caret.
    pub fn caret(&self, at: Position) -> [f32; 3] {
        let height = self.style.line_height;
        let (row, x) = self.lines.caret(&self.text, at, self.alignment());
        [x, row as f32 * height, height]
    }

    /// Returns the caret position nearest to a point.
    pub fn position_at(&self, x: f32, y: f32) -> Position {
        let row = (y / self.style.line_height).max(0.0) as usize;
        self.lines.position_at(&self.text, row, x, self.alignment())
    }

    /// Calls `each` with the rectangles that cover a range of the text, row by row.
    pub fn highlight(&self, range: Range<usize>, mut each: impl FnMut(Rect)) {
        let height = self.style.line_height;
        (self.lines).highlight(&self.text, range, self.alignment(), |row, from, to| {
            each(Rect::new(from, row as f32 * height, to - from, height));
        });
    }

    /// Returns the width of the widest word, the least that breaks no word.
    pub fn min_width(&self) -> f32 {
        self.lines.widest_word()
    }

    pub fn extent(&self) -> (f32, f32) {
        let height = self.lines.rows() as f32 * self.style.line_height;
        (self.lines.width(), height)
    }
}
