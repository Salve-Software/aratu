//! Where bars may be: where the image has many edges that all go the same way.

use crate::Luma;

const BLOCK: usize = 8;
const BLOCKS_AROUND: usize = 4;
const WINDOW: usize = 2 * BLOCKS_AROUND + 1;
const MOST_CANDIDATES: usize = 12;
const LEAST_COHERENCE: f32 = 0.62;
const LEAST_ENERGY_IN_PIXEL: f32 = 60.0;

// Squares of gradients, turned by twice their angle: an edge from dark to bright adds to one from bright to dark.
#[derive(Clone, Copy, Default)]
struct Gradients {
    cosine: f32,
    sine: f32,
    energy: f32,
}

impl Gradients {
    fn add(&mut self, other: Self, times: f32) {
        self.cosine += other.cosine * times;
        self.sine += other.sine * times;
        self.energy += other.energy * times;
    }

    fn aligned_energy(&self) -> f32 {
        self.cosine.hypot(self.sine)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Candidate {
    pub center: [f32; 2],
    pub across: [f32; 2],
}

impl Candidate {
    pub(super) fn moved_along_bars(self, pixels: f32) -> Self {
        let ([x, y], [dx, dy]) = (self.center, self.across);
        Self {
            center: [x - dy * pixels, y + dx * pixels],
            ..self
        }
    }
}

pub(super) fn candidates(luma: Luma) -> Vec<Candidate> {
    let columns = luma.width / BLOCK;
    let gradients = in_windows(&in_blocks(luma, columns), columns);
    let mut likely: Vec<(f32, usize)> = Vec::new();
    for (at, gradients) in gradients.iter().enumerate() {
        let energy = gradients.aligned_energy();
        let least = LEAST_ENERGY_IN_PIXEL * (WINDOW * BLOCK).pow(2) as f32;
        if energy > least.max(LEAST_COHERENCE * gradients.energy) {
            likely.push((energy, at));
        }
    }
    likely.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    let mut blocks: Vec<[usize; 2]> = Vec::new();
    for (_, at) in likely {
        let block = [at % columns, at / columns];
        let is_near = |other: &[usize; 2]| {
            (0..2).all(|axis| block[axis].abs_diff(other[axis]) <= BLOCKS_AROUND)
        };
        if !blocks.iter().any(is_near) {
            blocks.push(block);
        }
        if blocks.len() == MOST_CANDIDATES {
            break;
        }
    }
    let candidates = blocks.into_iter().map(|block| {
        let gradients = gradients[block[1] * columns + block[0]];
        let angle = gradients.sine.atan2(gradients.cosine) / 2.0;
        Candidate {
            center: block.map(|at| (at as f32 + 0.5) * BLOCK as f32),
            across: [angle.cos(), angle.sin()],
        }
    });
    candidates.collect()
}

fn in_blocks(luma: Luma, columns: usize) -> Vec<Gradients> {
    let rows = luma.height / BLOCK;
    let mut gradients = Vec::with_capacity(columns * rows);
    for top in 0..rows {
        let mut sums = vec![[0_i32; 3]; columns];
        for y in (top * BLOCK).max(1)..((top + 1) * BLOCK).min(luma.height - 1) {
            let lines = [y - 1, y, y + 1].map(|y| luma.row(y));
            for (column, sums) in sums.iter_mut().enumerate() {
                add_products(sums, lines, column * BLOCK);
            }
        }
        gradients.extend(sums.into_iter().map(|[xx, yy, xy]| Gradients {
            cosine: (xx - yy) as f32,
            sine: (2 * xy) as f32,
            energy: (xx + yy) as f32,
        }));
    }
    gradients
}

fn add_products(sums: &mut [i32; 3], [above, here, below]: [&[u8]; 3], left: usize) {
    let from = left.max(1);
    let end = (left + BLOCK).min(here.len() - 1);
    let (before, after) = (&here[from - 1..end - 1], &here[from + 1..=end]);
    let (above, below) = (&above[from..end], &below[from..end]);
    for at in 0..end - from {
        let x = i32::from(after[at]) - i32::from(before[at]);
        let y = i32::from(below[at]) - i32::from(above[at]);
        sums[0] += x * x;
        sums[1] += y * y;
        sums[2] += x * y;
    }
}

fn in_windows(gradients: &[Gradients], columns: usize) -> Vec<Gradients> {
    let rows = gradients.len() / columns.max(1);
    let in_rows = in_line_windows(gradients, columns, rows, |row, at| row * columns + at);
    in_line_windows(&in_rows, rows, columns, |column, at| at * columns + column)
}

fn in_line_windows(
    gradients: &[Gradients],
    length: usize,
    lines: usize,
    index: impl Fn(usize, usize) -> usize,
) -> Vec<Gradients> {
    let mut sums = vec![Gradients::default(); gradients.len()];
    for line in 0..lines {
        let mut sum = Gradients::default();
        for end in 0..length + BLOCKS_AROUND {
            if end < length {
                sum.add(gradients[index(line, end)], 1.0);
            }
            if end >= WINDOW {
                sum.add(gradients[index(line, end - WINDOW)], -1.0);
            }
            if end >= BLOCKS_AROUND {
                sums[index(line, end - BLOCKS_AROUND)] = sum;
            }
        }
    }
    sums
}
