//! A text whose lines differ in size, in place and in what stands before them. Each is a paragraph.

pub(crate) mod stack;

use std::borrow::Cow;
use std::ops::Range;

use aratu_scene::{Rect, Rgba, Scene};

use crate::glyph_cache::AtlasFull;
use crate::paragraph::Change;
use crate::{EmittedGlyph, Ground, Paragraph, Position, Span, TextStyle, TextSystem};

/// How a line is, beside the text that it is in. Its lengths count in letters of that text.
#[derive(Clone, Debug, PartialEq)]
pub struct LineLook {
    pub scale: f32,
    pub letters: Span,
    pub indent: f32,
    pub above: f32,
    pub mark: Option<LineMark>,
    pub ground: Option<LineGround>,
}

/// What is behind a line, as one for all lines after each other that have it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineGround {
    /// A color from side to side.
    Box(Rgba),
    /// A bar before its letters.
    Bar(Rgba),
}

/// What stands before the letters of a line, as the number of an item, or the icon of its `look`.
#[derive(Clone, Debug, PartialEq)]
pub struct LineMark {
    pub letters: Cow<'static, str>,
    pub look: Span,
    pub scale: f32,
    pub takes_taps: bool,
}

impl Default for LineLook {
    fn default() -> Self {
        Self {
            scale: 1.0,
            letters: Span::default(),
            indent: 0.0,
            above: 0.0,
            mark: None,
            ground: None,
        }
    }
}

/// A line with a look of its own, and the styles of its parts, each with the byte where it ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyledLine {
    pub text: String,
    pub spans: Vec<(usize, Span)>,
    pub look: LineLook,
}

// It is asked by a table of functions, for them to be left out of an app that has no such text.
pub(crate) trait Stacked {
    fn boxed(&self) -> Box<dyn Stacked>;
    fn replace(
        &mut self,
        text: &mut TextSystem,
        lines: Range<usize>,
        by: Vec<StyledLine>,
    ) -> Change;
    fn restyle(&mut self, text: &mut TextSystem, style: TextStyle);
    fn mirror(&mut self, text: &mut TextSystem, is_mirrored: bool);
    fn set_width(&mut self, text: &mut TextSystem, width: Option<f32>);
    fn size_at(&mut self, text: &mut TextSystem, width: Option<f32>) -> (f32, f32);
    fn caret(&self, text: &TextSystem, at: Position) -> [f32; 3];
    fn position_at(&self, text: &TextSystem, at: [f32; 2]) -> Position;
    fn highlight(&self, text: &TextSystem, range: Range<usize>) -> Vec<Rect>;
    fn emit(
        &self,
        text: &mut TextSystem,
        rows: Range<usize>,
        into: (f32, &mut Scene, &mut Vec<EmittedGlyph>),
    ) -> Result<(), AtlasFull>;
    fn recolor(&mut self, color: Rgba);
    fn bytes_of(&self, lines: &Range<usize>) -> Range<usize>;
    fn first(&self) -> &Paragraph;
    fn rows(&self) -> usize;
    fn rows_between(&self, from: f32, to: f32) -> Range<usize>;
    fn next_row_from(&self, y: f32) -> f32;
    fn start_of_row(&self, row: usize) -> usize;
    fn runs_from_right_at(&self, at: Position) -> bool;
    fn is_aligned(&self) -> bool;
    fn extent(&self) -> (f32, f32);
    fn min_width(&self) -> f32;
    fn overhang(&self) -> [f32; 2];
    fn heap_size(&self) -> usize;
    fn count(&self) -> usize;
    fn has_grounds(&self) -> bool;
    fn grounds(&self, text: &TextSystem, rows: Range<usize>, each: &mut dyn FnMut(Rect, Ground));
    fn mark_at(&self, at: [f32; 2]) -> Option<usize>;
    fn mark_frame(&self, line: usize) -> Option<Rect>;
}

impl Clone for Box<dyn Stacked> {
    fn clone(&self) -> Self {
        (**self).boxed()
    }
}
