//! Adds up, down each column of pixels, how much of each one the edges of an outline cover.

use crate::Point;

pub(super) const PIXELS_AT_ONCE: usize = 16;
const LEAST_FLAT: usize = 4;

#[derive(Default)]
pub(super) struct Sums {
    changes: Vec<f32>,
    covered: Vec<f32>,
}

impl Sums {
    // Tells of each row how much more is covered than in the one over it, to be added to that.
    pub(super) fn add_edges(
        &mut self,
        edges: &[[Point; 2]],
        [left, top]: Point,
        [width, height]: [usize; 2],
        mut row: impl FnMut(usize, &[f32], &mut [f32]),
    ) {
        if width == 0 {
            return;
        }
        let columns = width.next_multiple_of(PIXELS_AT_ONCE);
        self.changes.clear();
        self.changes.resize(columns * (height + 2), 0.0);
        for edge in edges {
            let [from, to] = edge.map(|[x, y]| [x - left, y - top]);
            add_edge(&mut self.changes, columns, from, to);
        }
        self.covered.clear();
        self.covered.resize(columns, 0.0);
        let changes = self.changes.chunks_exact(columns).take(height);
        for (at, changes) in changes.enumerate() {
            row(at, changes, &mut self.covered);
        }
    }
}

fn add_edge(changes: &mut [f32], columns: usize, from: Point, to: Point) {
    if from[0] == to[0] {
        return;
    }
    let (way, [x, y], end) = if from[0] < to[0] {
        (1.0, from, to)
    } else {
        (-1.0, to, from)
    };
    let (first, last) = (x as usize, end[0].ceil() as usize - 1);
    if first == last {
        add_ramp(
            &mut changes[first..],
            columns,
            [y, end[1]],
            way * (end[0] - x),
        );
        return;
    }
    let slope = (end[1] - y) / (end[0] - x);
    let part = (first + 1) as f32 - x;
    let mut at = y + part * slope;
    add_ramp(&mut changes[first..], columns, [y, at], way * part);
    let (row, between) = (y as usize, last - first - 1);
    if between >= LEAST_FLAT && row == end[1] as usize {
        let (row_in_it, row_below) = changes[row * columns..][..2 * columns].split_at_mut(columns);
        let cells = row_in_it[first + 1..last].iter_mut();
        let cells = cells.zip(&mut row_below[first + 1..last]);
        let middle = at + 0.5 * slope - row as f32;
        for (step, (cell, below)) in (0_u32..).zip(cells) {
            let past = way * (middle + step as f32 * slope);
            *cell += way - past;
            *below += past;
        }
        at += between as f32 * slope;
    } else {
        for column in first + 1..last {
            let next = at + slope;
            add_ramp(&mut changes[column..], columns, [at, next], way);
            at = next;
        }
    }
    let part = end[0] - last as f32;
    add_ramp(&mut changes[last..], columns, [at, end[1]], way * part);
}

// How much of each pixel of a column is below a line across it, less the same of the pixel over it.
#[inline]
fn add_ramp(cells: &mut [f32], columns: usize, [from, to]: [f32; 2], width: f32) {
    let (low, high) = (from.min(to), from.max(to));
    let (first, last) = (low as usize, high as usize);
    let mut cell = first * columns;
    let (mut below, mut covered) = (0.0, 0.0);
    if first < last {
        let bend = 0.5 / (high - low);
        for row in first..last {
            let down = (row + 1) as f32 - low;
            let sum = down * down * bend;
            let now = sum - below;
            cells[cell] += width * (now - covered);
            (below, covered) = (sum, now);
            cell += columns;
        }
    }
    let now = (last + 1) as f32 - (low + high) * 0.5 - below;
    cells[cell] += width * (now - covered);
    cells[cell + columns] += width * (1.0 - now);
}
