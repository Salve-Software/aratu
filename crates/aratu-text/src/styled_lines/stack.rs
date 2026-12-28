//! Lines one under the other, each laid out by itself.

use std::ops::Range;

use aratu_scene::{Rect, Rgba, Scene};

use super::{LineGround, LineLook, Stacked, StyledLine};
use crate::glyph_cache::AtlasFull;
use crate::paragraph::Change;
use crate::{EmittedGlyph, Ground, Paragraph, Position, Span, TextStyle, TextSystem};

const MARK_SLOP: f32 = 8.0;

// In letters of the text, as the lengths of a look.
const BETWEEN_MARK_AND_LETTERS: f32 = 0.45;
const PAST_THE_LINES: f32 = 0.35;
const RADIUS_OF_A_BOX: f32 = 0.5;
const WIDTH_OF_A_BAR: f32 = 0.19;

#[derive(Clone)]
struct Line {
    letters: Paragraph,
    mark: Option<Box<Paragraph>>,
    look: LineLook,
}

// Where a line is, apart from the rest of it, which is large: each letter that is typed goes through them.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    start: usize,
    length: usize,
    first_row: usize,
    rows: usize,
    top: f32,
    above: f32,
    height: f32,
    row_height: f32,
    width: f32,
    least_width: f32,
    unwrapped_width: f32,
    overhang: [f32; 2],
    is_aligned: bool,
    has_ground: bool,
}

#[derive(Clone, Copy, Default)]
struct Whole {
    width: f32,
    height: f32,
    least_width: f32,
    unwrapped: (f32, f32),
    overhang: [f32; 2],
    is_aligned: bool,
    has_grounds: bool,
}

#[derive(Clone)]
pub(crate) struct StyledLines {
    lines: Vec<Line>,
    places: Vec<Place>,
    whole: Whole,
    style: TextStyle,
    width: Option<f32>,
    is_mirrored: bool,
}

fn scaled(style: TextStyle, scale: f32, own: &Span) -> TextStyle {
    let style = own.apply_to(style);
    TextStyle {
        size: style.size * scale,
        line_height: style.line_height.map(|height| height * scale),
        letter_spacing: style.letter_spacing * scale,
        color: own.color.unwrap_or(style.color),
        max_lines: None,
        ..style
    }
}

impl Place {
    fn end(&self) -> usize {
        self.start + self.length
    }

    fn rows(&self) -> Range<usize> {
        self.first_row..self.first_row + self.rows
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }
}

impl StyledLines {
    pub(crate) fn new(style: TextStyle, width: Option<f32>, is_mirrored: bool) -> Self {
        Self {
            lines: Vec::new(),
            places: Vec::new(),
            whole: Whole::default(),
            style,
            width,
            is_mirrored,
        }
    }

    // What was laid out anew is measured at another width without a change of its own.
    fn fit(&self, text: &mut TextSystem, line: &mut Line) -> Place {
        let indent = line.look.indent * self.style.size;
        let room = self.width.map(|width| (width - indent).max(0.0));
        text.set_width(&mut line.letters, room);
        line.letters.take_change();
        let letters = &line.letters;
        let (width, height) = letters.extent();
        Place {
            length: letters.text().len(),
            rows: letters.rows(),
            above: line.look.above * self.style.size,
            height,
            row_height: letters.line_height(),
            width: indent + width,
            least_width: indent + letters.min_width(),
            unwrapped_width: indent + letters.lines.unwrapped_width(),
            overhang: letters.overhang(),
            is_aligned: letters.alignment_width().is_some(),
            has_ground: line.look.ground.is_some() || letters.has_grounds(),
            ..Place::default()
        }
    }

    fn lay_out_line(&self, text: &mut TextSystem, of: StyledLine) -> (Line, Place) {
        let own = scaled(self.style, of.look.scale, &of.look.letters);
        let mut letters = Paragraph::new(own);
        letters.set_mirrored(self.is_mirrored);
        text.set_spans(&mut letters, of.text, of.spans, own);
        let mark = of.look.mark.as_ref().map(|mark| {
            let own = scaled(self.style, mark.scale, &mark.look);
            let mut shown = Paragraph::new(own);
            shown.set_mirrored(self.is_mirrored);
            match mark.look.icon {
                Some(icon) => text.set_icon(&mut shown, icon, own),
                None => text.reset(&mut shown, mark.letters.clone(), own),
            }
            Box::new(shown)
        });
        let look = of.look;
        let mut line = Line {
            letters,
            mark,
            look,
        };
        let place = self.fit(text, &mut line);
        (line, place)
    }

    fn lay_out(&mut self, text: &mut TextSystem) {
        for line in std::mem::take(&mut self.lines) {
            let content = StyledLine {
                text: line.letters.text().to_owned(),
                spans: line.letters.content.spans.to_vec(),
                look: line.look,
            };
            let (line, place) = self.lay_out_line(text, content);
            self.places[self.lines.len()] = place;
            self.lines.push(line);
        }
        self.stack();
    }

    fn stack(&mut self) {
        let (mut start, mut row, mut whole) = (0, 0, Whole::default());
        for (at, place) in self.places.iter_mut().enumerate() {
            let (across, down) = &mut whole.unwrapped;
            *across = across.max(place.unwrapped_width);
            if at > 0 {
                whole.height += place.above;
                *down += place.above;
            }
            *down += place.row_height;
            (place.start, place.first_row, place.top) = (start, row, whole.height);
            (start, row) = (place.end() + 1, row + place.rows);
            whole.height += place.height;
            whole.width = whole.width.max(place.width);
            whole.least_width = whole.least_width.max(place.least_width);
            whole.overhang = [0, 1].map(|side| whole.overhang[side].max(place.overhang[side]));
            whole.is_aligned |= place.is_aligned;
            whole.has_grounds |= place.has_ground;
        }
        self.whole = whole;
    }

    fn line_with(&self, byte: usize) -> usize {
        let after = self.places.partition_point(|place| place.start <= byte);
        after.saturating_sub(1)
    }

    fn line_at(&self, y: f32) -> usize {
        let after = self.places.partition_point(|place| place.top <= y);
        after.saturating_sub(1)
    }

    fn lines_with(&self, rows: &Range<usize>) -> Range<usize> {
        let places = &self.places;
        let first = places.partition_point(|place| place.rows().end <= rows.start);
        first..places.partition_point(|place| place.first_row < rows.end)
    }

    fn indent(&self, line: &Line) -> f32 {
        line.look.indent * self.style.size
    }

    fn is_from_right(&self, line: &Line) -> bool {
        self.is_mirrored || line.letters.runs_from_right_at(Position::default())
    }

    fn left(&self, line: &Line) -> f32 {
        if self.is_from_right(line) {
            0.0
        } else {
            self.indent(line)
        }
    }

    fn mark_place(&self, at: usize, mark: &Paragraph) -> [f32; 2] {
        let line = &self.lines[at];
        let gap = BETWEEN_MARK_AND_LETTERS * self.style.size;
        let (width, height) = mark.extent();
        let indent = self.indent(line);
        let left = if self.is_from_right(line) {
            self.width.unwrap_or(self.whole.width) - indent + gap
        } else {
            (indent - gap - width).max(0.0)
        };
        let down = if mark.icon().is_some() {
            (line.letters.line_height() - height) / 2.0
        } else {
            line.letters.baseline() - mark.baseline()
        };
        [left, self.places[at].top + down]
    }

    fn lines_on_one_ground(&self, at: usize) -> Range<usize> {
        let ground = self.lines[at].look.ground;
        let is_on_it = |line: &&Line| ground.is_some() && line.look.ground == ground;
        let before = self.lines[..at].iter().rev().take_while(is_on_it).count();
        let after = self.lines[at + 1..].iter().take_while(is_on_it).count();
        at - before..at + 1 + after
    }

    fn paint_ground(
        &self,
        ground: LineGround,
        lines: Range<usize>,
        each: &mut dyn FnMut(Rect, Ground),
    ) {
        let top = self.places[lines.start].top;
        let bottom = self.places[lines.end - 1].bottom();
        let (size, width) = (self.style.size, self.width.unwrap_or(self.whole.width));
        let (rect, color, radius) = match ground {
            LineGround::Box(color) => {
                let past = PAST_THE_LINES * size;
                let rect = Rect::new(0.0, top - past, width, bottom - top + 2.0 * past);
                (rect, color, RADIUS_OF_A_BOX * size)
            }
            LineGround::Bar(color) => {
                let bar = WIDTH_OF_A_BAR * size;
                let is_at_right = self.is_from_right(&self.lines[lines.start]);
                let left = if is_at_right { width - bar } else { 0.0 };
                (Rect::new(left, top, bar, bottom - top), color, bar / 2.0)
            }
        };
        each(rect, Ground { color, radius });
    }
}

// What goes on in the next line covers the last row as if there were a letter after it.
fn cover_to_the_edge(text: &TextSystem, letters: &Paragraph, from: usize, covered: &mut Vec<Rect>) {
    let (lines, across, height) = (&letters.lines, letters.alignment(), letters.line_height());
    let edge = across.width.unwrap_or_else(|| lines.width());
    let row = lines.rows() - 1;
    let top = row as f32 * height;
    let first = covered.partition_point(|rect| rect.y < top - 0.01);
    if lines.runs_one_way() {
        let start = || text.caret(letters, from.into())[0];
        let x = covered.get(first).map_or_else(start, |rect| rect.x);
        covered.truncate(first);
        return covered.push(Rect::new(x, top, (edge - x).max(0.0), height));
    }
    let [left, right] = lines.sides_of_row(row, across);
    if letters.runs_from_right_at(letters.text().len().into()) {
        match covered.get_mut(first) {
            Some(rect) if (rect.x - left).abs() < 0.01 => (rect.x, rect.w) = (0.0, rect.x + rect.w),
            _ => covered.insert(first, Rect::new(0.0, top, left, height)),
        }
    } else {
        let past = Rect::new(right, top, (edge - right).max(0.0), height);
        match covered[first..].last_mut() {
            Some(rect) if (rect.x + rect.w - right).abs() < 0.01 => rect.w += past.w,
            _ => covered.push(past),
        }
    }
}

impl Stacked for StyledLines {
    fn boxed(&self) -> Box<dyn Stacked> {
        Box::new(self.clone())
    }

    fn replace(
        &mut self,
        text: &mut TextSystem,
        lines: Range<usize>,
        by: Vec<StyledLine>,
    ) -> Change {
        let rows_of = |own: &Self, lines: Range<usize>| {
            let of_lines = own.places.get(lines).unwrap_or_default();
            let ends = of_lines.first().zip(of_lines.last());
            ends.map(|(first, last)| first.first_row..last.rows().end)
        };
        let (before, height) = (rows_of(self, lines.clone()), self.whole.height);
        let after = lines.start..lines.start + by.len();
        let new = by.into_iter().map(|line| self.lay_out_line(text, line));
        let (new, places): (Vec<Line>, Vec<Place>) = new.unzip();
        self.lines.splice(lines.clone(), new);
        self.places.splice(lines, places);
        self.stack();
        let after = rows_of(self, after);
        let is_as_tall = height == self.whole.height;
        match after.filter(|rows| is_as_tall && before.as_ref() == Some(rows)) {
            Some(rows) => Change::Rows(rows),
            None => Change::All,
        }
    }

    fn restyle(&mut self, text: &mut TextSystem, style: TextStyle) {
        (self.style, self.width) = (style, None);
        self.lay_out(text);
    }

    fn mirror(&mut self, text: &mut TextSystem, is_mirrored: bool) {
        self.is_mirrored = is_mirrored;
        self.lay_out(text);
    }

    fn set_width(&mut self, text: &mut TextSystem, width: Option<f32>) {
        self.width = width;
        let mut lines = std::mem::take(&mut self.lines);
        for (at, line) in lines.iter_mut().enumerate() {
            self.places[at] = self.fit(text, line);
        }
        self.lines = lines;
        self.stack();
    }

    fn size_at(&mut self, text: &mut TextSystem, width: Option<f32>) -> (f32, f32) {
        match width {
            _ if self.width == width => return self.extent(),
            None => return self.whole.unwrapped,
            Some(_) => {}
        }
        let (mut widest, mut height) = (0.0_f32, 0.0);
        for (at, line) in self.lines.iter_mut().enumerate() {
            let indent = line.look.indent * self.style.size;
            let room = width.map(|width| (width - indent).max(0.0));
            let (across, down) = text.size_at(&mut line.letters, room);
            if at > 0 {
                height += self.places[at].above;
            }
            height += down;
            widest = widest.max(indent + across);
        }
        (widest, height)
    }

    fn caret(&self, text: &TextSystem, at: Position) -> [f32; 3] {
        let index = self.line_with(at.byte);
        let (line, place) = (&self.lines[index], &self.places[index]);
        let byte = at.byte - place.start;
        let [x, top, height] = text.caret(&line.letters, Position { byte, ..at });
        [self.left(line) + x, place.top + top, height]
    }

    fn position_at(&self, text: &TextSystem, [x, y]: [f32; 2]) -> Position {
        let index = self.line_at(y);
        let (line, place) = (&self.lines[index], &self.places[index]);
        let at = text.position_at(&line.letters, x - self.left(line), y - place.top);
        Position {
            byte: place.start + at.byte,
            ..at
        }
    }

    fn highlight(&self, text: &TextSystem, range: Range<usize>) -> Vec<Rect> {
        let mut all = Vec::new();
        if range.is_empty() {
            return all;
        }
        let places = &self.places;
        let first = places.partition_point(|place| place.end() < range.start);
        let last = places.partition_point(|place| place.start < range.end);
        for at in first..last {
            let (line, place) = (&self.lines[at], &places[at]);
            let from = range.start.max(place.start) - place.start;
            let to = range.end.min(place.end()) - place.start;
            let next = places.get(at + 1).filter(|_| range.end > place.end());
            let gap = next.map_or(0.0, |next| next.above);
            let left = self.left(line);
            let mut covered = Vec::new();
            text.highlight(&line.letters, from..to, |rect| covered.push(rect));
            if next.is_some() {
                cover_to_the_edge(text, &line.letters, from, &mut covered);
            }
            for rect in covered {
                let is_last = rect.y + rect.h > place.height - 0.01;
                let height = if is_last { rect.h + gap } else { rect.h };
                all.push(Rect::new(left + rect.x, place.top + rect.y, rect.w, height));
            }
        }
        all
    }

    fn emit(
        &self,
        text: &mut TextSystem,
        rows: Range<usize>,
        (scale, scene, out): (f32, &mut Scene, &mut Vec<EmittedGlyph>),
    ) -> Result<(), AtlasFull> {
        for at in self.lines_with(&rows) {
            let (line, own) = (&self.lines[at], self.places[at].rows());
            let mut place = |of: &Paragraph, rows: Range<usize>, corner: [f32; 2]| {
                let from = out.len();
                let result = text.emit_rows(of, rows, scale, scene, out);
                let [left, down] = corner.map(|side| (side * scale).round() / scale);
                for glyph in &mut out[from..] {
                    glyph.rect = glyph.rect.at(glyph.rect.x + left, glyph.rect.y + down);
                    glyph.row += own.start as u32;
                }
                result
            };
            if let Some(mark) = line.mark.as_ref().filter(|_| rows.contains(&own.start)) {
                place(mark, 0..mark.rows(), self.mark_place(at, mark))?;
            }
            let seen = rows.start.max(own.start) - own.start..rows.end.min(own.end) - own.start;
            place(&line.letters, seen, [self.left(line), self.places[at].top])?;
        }
        Ok(())
    }

    fn recolor(&mut self, color: Rgba) {
        self.style.color = color;
        for line in &mut self.lines {
            let own = line.look.letters.color.unwrap_or(color);
            line.letters.content.style.color = own;
            if let Some((shown, mark)) = line.mark.as_mut().zip(line.look.mark.as_ref()) {
                shown.content.style.color = mark.look.color.unwrap_or(color);
            }
        }
    }

    // With the end of the last one, or that of the line before if there is none after them.
    fn bytes_of(&self, lines: &Range<usize>) -> Range<usize> {
        let end = self.places.last().map_or(0, Place::end);
        let start_of = |line: usize| self.places.get(line).map(|place| place.start);
        match (start_of(lines.start), start_of(lines.end)) {
            (Some(from), Some(next)) => from..next,
            (Some(from), None) => from.saturating_sub(1)..end,
            (None, _) => end..end,
        }
    }

    fn first(&self) -> &Paragraph {
        &self.lines[0].letters
    }

    fn rows(&self) -> usize {
        self.places.last().map_or(0, |place| place.rows().end)
    }

    fn rows_between(&self, from: f32, to: f32) -> Range<usize> {
        let row_at = |y: f32| {
            let place = &self.places[self.line_at(y)];
            (place, ((y - place.top) / place.row_height).max(0.0))
        };
        let ((first, down), (last, until)) = (row_at(from), row_at(to));
        let start = first.first_row + down.floor() as usize;
        let end = last.first_row + until.ceil() as usize;
        start.min(first.rows().end)..end.min(last.rows().end)
    }

    fn next_row_from(&self, y: f32) -> f32 {
        let at = self.line_at(y);
        let is_past = y >= self.places[at].bottom() - 0.01;
        let next = self.places.get(at + 1).filter(|_| is_past);
        next.map_or(y, |next| next.top)
    }

    fn start_of_row(&self, row: usize) -> usize {
        let at = self.lines_with(&(row..row + 1)).start;
        let place = &self.places[at];
        let own = &self.lines[at].letters;
        place.start + own.start_of_row(row - place.first_row)
    }

    fn runs_from_right_at(&self, at: Position) -> bool {
        let line = self.line_with(at.byte);
        let byte = at.byte - self.places[line].start;
        let letters = &self.lines[line].letters;
        letters.runs_from_right_at(Position { byte, ..at })
    }

    fn is_aligned(&self) -> bool {
        self.whole.is_aligned
    }

    fn extent(&self) -> (f32, f32) {
        (self.whole.width, self.whole.height)
    }

    fn min_width(&self) -> f32 {
        self.whole.least_width
    }

    fn overhang(&self) -> [f32; 2] {
        self.whole.overhang
    }

    fn heap_size(&self) -> usize {
        let own = |line: &Line| {
            let of_mark = |mark: &Paragraph| size_of::<Paragraph>() + mark.heap_size();
            let mark = line.mark.as_deref().map_or(0, of_mark);
            size_of::<Line>() + size_of::<Place>() + line.letters.heap_size() + mark
        };
        self.lines.iter().map(own).sum()
    }

    fn count(&self) -> usize {
        self.lines.len()
    }

    fn has_grounds(&self) -> bool {
        self.whole.has_grounds
    }

    fn grounds(&self, text: &TextSystem, rows: Range<usize>, each: &mut dyn FnMut(Rect, Ground)) {
        let seen = self.lines_with(&rows);
        let mut at = seen.start;
        while at < seen.end {
            let around = self.lines_on_one_ground(at);
            if let Some(ground) = self.lines[at].look.ground {
                self.paint_ground(ground, around.clone(), each);
            }
            at = around.end;
        }
        for at in seen {
            let (line, top) = (&self.lines[at], self.places[at].top);
            let left = self.left(line);
            text.grounds(
                &line.letters,
                0..line.letters.rows(),
                &mut |rect, ground| {
                    each(rect.at(left + rect.x, top + rect.y), ground);
                },
            );
        }
    }

    fn mark_at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        let at = self.line_at(y);
        let frame = self.mark_frame(at)?;
        let is_beside = x > frame.x && x < frame.x + frame.w;
        (is_beside && y > frame.y && y < frame.y + frame.h).then_some(at)
    }

    fn mark_frame(&self, at: usize) -> Option<Rect> {
        let (line, top) = (self.lines.get(at)?, self.places.get(at)?.top);
        let takes_taps = line.look.mark.as_ref().is_some_and(|mark| mark.takes_taps);
        let mark = line.mark.as_deref().filter(|_| takes_taps)?;
        let ([left, _], (width, _)) = (self.mark_place(at, mark), mark.extent());
        let height = line.letters.line_height() + 2.0 * MARK_SLOP;
        let width = width + 2.0 * MARK_SLOP;
        Some(Rect::new(left - MARK_SLOP, top - MARK_SLOP, width, height))
    }
}
