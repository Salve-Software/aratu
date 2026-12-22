//! A text that was laid out: its rows, its size, and the places in it.

use std::ops::Range;

use aratu_scene::{Rect, Rgba};

use crate::icons::Icon;
use crate::lines::Lines;
use crate::lines::placing::Across;
use crate::spans::Spans;
use crate::style::{Align, TextStyle};

/// A place for a caret: before a byte, or after what is before it when a row broke right there.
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

/// An already shaped text, which keeps the lines to measure and emit without shaping again.
pub struct Paragraph {
    pub(crate) style: TextStyle,
    pub(crate) width: Option<f32>,
    pub(crate) icon: Option<Icon>,
    pub(crate) spans: Spans,
    pub(crate) lines: Lines,
    pub(crate) change: Change,
}

/// What in a paragraph is not where it was, or not as it was: some of its rows, or all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    #[default]
    None,
    Rows(Range<usize>),
    All,
}

impl Change {
    /// Has this change also be another that came after it.
    pub(crate) fn join(&mut self, next: Self) {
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
    /// One with nothing in it, to be given a text or an icon.
    pub fn new(style: TextStyle) -> Self {
        Self {
            style,
            width: None,
            icon: None,
            spans: Spans::default(),
            lines: Lines::default(),
            change: Change::All,
        }
    }

    /// Whether parts of it are set in other ways than the rest, as in colors of their own.
    pub fn has_spans(&self) -> bool {
        !self.spans.all.is_empty()
    }

    /// The icon that is all there is in it, if one is.
    pub fn icon(&self) -> Option<Icon> {
        self.icon
    }

    /// What changed in its rows since this was last asked, but for a new width to place them in.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.change)
    }

    /// Breaks the lines at its width, if they are not broken into the same rows already.
    pub(crate) fn wrap(&mut self) {
        if self.lines.wrap(self.width) {
            self.change = Change::All;
        }
    }

    /// The width its rows are placed across, when that is not just from the left.
    pub fn placed_across(&self) -> Option<f32> {
        let from_left = self.style.align == Align::Start && !self.lines.has_rtl();
        self.width.filter(|_| !from_left)
    }

    pub(crate) fn across(&self) -> Across {
        Across {
            align: self.style.align,
            width: self.width,
        }
    }

    /// The size of its font, in points.
    pub fn size(&self) -> f32 {
        self.style.size
    }

    /// How it looks.
    pub fn style(&self) -> TextStyle {
        self.style
    }

    /// How tall each of its rows is, in points.
    pub fn line_height(&self) -> f32 {
        self.style.line_height
    }

    /// How many rows it was broken into.
    pub fn rows(&self) -> usize {
        self.lines.rows()
    }

    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Applies to the glyphs emitted from now on; those already in the scene do not change.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    /// The x, top and height of a caret at a place in the paragraph's `text`.
    pub fn caret(&self, text: &str, at: Position) -> [f32; 3] {
        let height = self.style.line_height;
        let (row, x) = self.lines.caret(text, at, self.across());
        [x, row as f32 * height, height]
    }

    /// The place in the paragraph's `text` nearest to a point, for a caret put there.
    pub fn position_at(&self, text: &str, x: f32, y: f32) -> Position {
        let row = (y / self.style.line_height).max(0.0) as usize;
        self.lines.position_at(text, row, x, self.across())
    }

    /// Calls `each` with the rectangles of each row that has some of a range of the `text`.
    pub fn highlight(&self, text: &str, range: Range<usize>, mut each: impl FnMut(Rect)) {
        let height = self.style.line_height;
        (self.lines).highlight(text, range, self.across(), |row, from, to| {
            each(Rect::new(from, row as f32 * height, to - from, height));
        });
    }

    /// The narrowest the paragraph gets without breaking a word: its widest word.
    pub fn min_width(&self) -> f32 {
        self.lines.widest_word()
    }

    pub fn extent(&self) -> (f32, f32) {
        let height = self.lines.rows() as f32 * self.style.line_height;
        (self.lines.width(), height)
    }
}
