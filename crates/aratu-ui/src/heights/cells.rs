//! Rows that share lines, as the cells of a grid do. A line is as tall as the tallest of its cells.

use super::Heights;
use super::of_lines::LineHeights;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Columns {
    Number(usize),
    AtLeast(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    Column(usize),
    WholeLine,
}

// How the cells of a line share its breadth, in whole pixels. The first ones get those that are left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Share {
    pub(crate) breadth: f32,
    pub(crate) scale: f32,
    columns: usize,
    gap: usize,
    narrow: usize,
    wider: usize,
}

impl Share {
    pub(crate) fn new(columns: usize, breadth: f32, gap: f32, scale: f32) -> Self {
        let pixels = |points: f32| (points * scale).round() as usize;
        let gap = pixels(gap);
        let of_cells = pixels(breadth).saturating_sub(gap * (columns - 1));
        Self {
            breadth,
            scale,
            columns,
            gap,
            narrow: of_cells / columns,
            wider: of_cells % columns,
        }
    }

    pub(crate) fn breadth_of(self, span: Span) -> f32 {
        match span {
            Span::WholeLine => self.breadth,
            Span::Column(column) => {
                (self.narrow + usize::from(column < self.wider)) as f32 / self.scale
            }
        }
    }

    pub(crate) fn start_of(self, span: Span) -> f32 {
        match span {
            Span::WholeLine => 0.0,
            Span::Column(column) => {
                let pitch = self.narrow + self.gap;
                (column * pitch + column.min(self.wider)) as f32 / self.scale
            }
        }
    }

    pub(crate) fn column_at(self, across: f32) -> usize {
        let pitch = (self.breadth + self.gap as f32 / self.scale) / self.columns as f32;
        ((across / pitch) as usize).min(self.columns - 1)
    }
}

type FirstAndLast = (usize, usize);
type BeforeAndNow = (usize, usize);

// What is asked of cells wherever a row is. Only `Cells::new` names it, so that an app without a grid
// has none of it.
#[derive(Debug)]
pub(super) struct Methods {
    are_equal: fn(&Cells, &Cells) -> bool,
    pub(super) place_of: fn(&Cells, &[usize], usize) -> (usize, Span),
    pub(super) in_lines: fn(&Cells, &[usize], FirstAndLast) -> FirstAndLast,
    pub(super) take_cells_of: fn(&mut Cells, &Cells, &[usize]) -> usize,
    pub(super) remap_measured: fn(&mut Heights, Option<&Heights>, &[BeforeAndNow]),
}

impl Methods {
    const OF_CELLS: Self = Self {
        are_equal: Cells::are_equal,
        place_of: Cells::place_of,
        in_lines: Cells::in_lines,
        take_cells_of: Cells::take_cells_of,
        remap_measured: Cells::remap_measured,
    };
}

#[derive(Clone, Debug)]
pub(super) struct Cells {
    pub(super) methods: &'static Methods,
    pub(super) asked: Columns,
    pub(super) columns: usize,
    told: Told,
    lines_of_headers: Vec<usize>,
}

// What was said of each cell is kept, for when the lines have another number of them.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    OfAll { count: usize },
    OfEach(Vec<f32>),
}

impl PartialEq for Cells {
    fn eq(&self, other: &Self) -> bool {
        (self.methods.are_equal)(self, other)
    }
}

impl Cells {
    pub(super) fn new(rows: &LineHeights, asked: Columns) -> Self {
        let count = rows.count();
        let told = match rows {
            LineHeights::Variable(_) => {
                Told::OfEach((0..count).map(|row| rows.height(row)).collect())
            }
            _ => Told::OfAll { count },
        };
        let columns = match asked {
            Columns::Number(columns) => columns.max(1),
            Columns::AtLeast(_) => 1,
        };
        Self {
            methods: &Methods::OF_CELLS,
            asked,
            columns,
            told,
            lines_of_headers: Vec::new(),
        }
    }

    pub(super) fn count(&self) -> usize {
        match &self.told {
            Told::OfAll { count } => *count,
            Told::OfEach(heights) => heights.len(),
        }
    }

    fn are_equal(&self, other: &Self) -> bool {
        let same_lines = self.columns == other.columns && self.told == other.told;
        same_lines && self.asked == other.asked && self.lines_of_headers == other.lines_of_headers
    }

    fn remap_measured(heights: &mut Heights, new: Option<&Heights>, kept: &[BeforeAndNow]) {
        let before = kept.iter().map(|(before, _)| heights.line_of(*before));
        let before: Vec<usize> = before.collect();
        let count = heights.take_rows_of(new);
        let now = kept.iter().map(|(_, now)| heights.line_of(*now));
        let mut lines: Vec<BeforeAndNow> = before.into_iter().zip(now).collect();
        lines.dedup_by_key(|(before, _)| *before);
        if let Some(measured) = heights.measured_lines() {
            *measured = measured.remapped(count, &lines);
        }
    }

    fn take_cells_of(&mut self, new: &Self, headers: &[usize]) -> usize {
        self.told.clone_from(&new.told);
        self.count_lines(headers)
    }

    fn place_of(&self, headers: &[usize], cell: usize) -> (usize, Span) {
        let before = headers.partition_point(|header| *header <= cell);
        let (first, line) = match before.checked_sub(1) {
            None => (0, 0),
            Some(at) if headers[at] == cell => return (self.lines_of_headers[at], Span::WholeLine),
            Some(at) => (headers[at] + 1, self.lines_of_headers[at] + 1),
        };
        let after = cell - first;
        let column = Span::Column(after % self.columns);
        (line + after / self.columns, column)
    }

    fn first_of(&self, headers: &[usize], line: usize) -> usize {
        let before = self
            .lines_of_headers
            .partition_point(|header| *header < line);
        let (first, start) = match before.checked_sub(1) {
            None => (0, 0),
            Some(at) => (headers[at] + 1, self.lines_of_headers[at] + 1),
        };
        let end = headers.get(before).copied().unwrap_or(self.count());
        (first + (line - start) * self.columns).min(end)
    }

    fn in_lines(&self, headers: &[usize], (first, last): FirstAndLast) -> FirstAndLast {
        (self.first_of(headers, first), self.first_of(headers, last))
    }

    pub(super) fn fit(&mut self, breadth: f32, gap: f32) -> bool {
        let Columns::AtLeast(least) = self.asked else {
            return false;
        };
        let columns = ((breadth + gap) / (least + gap)).floor().max(1.0) as usize;
        std::mem::replace(&mut self.columns, columns) != columns
    }

    fn count_lines(&mut self, headers: &[usize]) -> usize {
        let (mut line, mut from) = (0, 0);
        self.lines_of_headers.clear();
        for header in headers {
            line += (header - from).div_ceil(self.columns);
            self.lines_of_headers.push(line);
            (line, from) = (line + 1, header + 1);
        }
        line + self.count().saturating_sub(from).div_ceil(self.columns)
    }

    pub(super) fn divide(&mut self, headers: &[usize], lines: &mut LineHeights) {
        let number = self.count_lines(headers);
        match (lines, &self.told) {
            (LineHeights::Uniform { count, .. }, _) => *count = number,
            (LineHeights::Measured(measured), _) => {
                measured.clear();
                measured.resize(number);
            }
            (lines, Told::OfEach(heights)) => {
                let mut tallest = vec![0.0_f32; number];
                for (cell, height) in heights.iter().enumerate() {
                    let (line, _) = self.place_of(headers, cell);
                    tallest[line] = tallest[line].max(*height);
                }
                *lines = LineHeights::variable(tallest.into_iter());
            }
            (LineHeights::Variable(_), Told::OfAll { .. }) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heights::Heights;

    #[test]
    fn cells_in_a_line_start_and_end_together() {
        let cells = Heights::variable(vec![10.0, 30.0, 20.0, 5.0, 40.0]);
        let grid = cells.in_columns(Columns::Number(2));
        assert_eq!((grid.count(), grid.columns()), (5, 2));
        let places = [0, 1, 2, 3, 4].map(|cell| (grid.offset(cell, 3.0), grid.height(cell)));
        let lines = [(0.0, 30.0), (33.0, 20.0), (56.0, 40.0)];
        assert_eq!(places, [lines[0], lines[0], lines[1], lines[1], lines[2]]);
        assert_eq!(grid.extent(3.0), 96.0);
        assert_eq!(grid.visible(34.0, 40.0, 3.0), (2, 4));
        assert_eq!(grid.visible(34.0, 60.0, 3.0), (2, 5));
    }

    #[test]
    fn as_many_columns_as_fit_come_and_go_with_the_breadth() {
        let mut grid = Heights::uniform(10, 50.0).in_columns(Columns::AtLeast(100.0));
        for (breadth, columns, extent) in [(320.0, 3, 230.0), (99.0, 1, 590.0), (430.0, 4, 170.0)] {
            assert!(grid.fit(breadth, 10.0));
            assert_eq!((grid.columns(), grid.extent(10.0)), (columns, extent));
            assert!(!grid.fit(breadth, 10.0), "it fits already");
        }
    }

    #[test]
    fn cells_take_whole_pixels_and_leave_none_of_a_line() {
        for (columns, breadth, gap, scale) in [
            (4, 430.0, 10.0, 1.0),
            (3, 130.0, 0.0, 2.0),
            (3, 411.4, 4.0, 2.625),
            (7, 393.0, 1.5, 3.0),
            (5, 3.0, 1.0, 1.0),
        ] {
            let share = Share::new(columns, breadth, gap, scale);
            let pixels = |points: f32| (points * scale).round();
            let is_whole = |points: f32| (points * scale - pixels(points)).abs() < 0.001;
            for column in 0..columns - 1 {
                let (own, next) = (Span::Column(column), Span::Column(column + 1));
                let (start, width) = (share.start_of(own), share.breadth_of(own));
                assert!(is_whole(start) && is_whole(width), "{own:?}");
                let end = pixels(start + width) + pixels(gap);
                assert_eq!(pixels(share.start_of(next)), end, "{own:?}");
                assert_eq!(share.column_at(start + width / 2.0), column);
            }
            let last = Span::Column(columns - 1);
            let end = pixels(share.start_of(last) + share.breadth_of(last));
            assert_eq!(end, pixels(breadth).max(pixels(gap) * (columns - 1) as f32));
        }
    }
    #[test]
    fn a_header_has_a_line_for_itself() {
        let headers = [0, 1, 5, 9];
        let grid = Heights::uniform(11, 10.0).in_columns(Columns::Number(2));
        let grid = grid.with_headers(headers.into());
        let lines = [0, 1, 2, 2, 3, 4, 5, 5, 6, 7, 8];
        for (cell, line) in lines.into_iter().enumerate() {
            assert_eq!(
                grid.offset(cell, 0.0),
                f64::from(line) * 10.0,
                "cell {cell}"
            );
            let is_whole = grid.span_of(cell) == Span::WholeLine;
            assert_eq!(is_whole, headers.contains(&cell), "cell {cell}");
        }
        assert_eq!(grid.span_of(8), Span::Column(0));
        assert_eq!(grid.extent(0.0), 90.0);
        let seen = |line: usize| grid.visible(line as f64 * 10.0, line as f64 * 10.0 + 10.0, 0.0);
        let cells = (0..9).map(seen).collect::<Vec<_>>();
        let first = |line: i32| lines.iter().position(|one| *one == line).expect("a cell");
        let last = |line: i32| lines.iter().rposition(|one| *one == line).expect("a cell") + 1;
        assert!(
            cells
                .into_iter()
                .eq((0..9).map(|line| (first(line), last(line))))
        );
    }

    #[test]
    fn a_line_among_headers_is_as_tall_as_the_tallest_of_it() {
        let cells = Heights::variable(vec![5.0, 30.0, 20.0, 10.0, 6.0, 40.0]);
        let grid = cells.with_headers([0, 4].into());
        let grid = grid.in_columns(Columns::Number(3));
        let heights = [0, 1, 2, 3, 4, 5].map(|cell| grid.height(cell));
        assert_eq!(heights, [5.0, 30.0, 30.0, 30.0, 6.0, 40.0]);
    }
}
