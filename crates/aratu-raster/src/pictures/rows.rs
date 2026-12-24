//! Rows of an image as wide as they are shown. Each one is stretched once, for the row of pixels
//! that follows is between the same two or the next ones.

use crate::blend::EVEN_BYTES;

const STEPS: u32 = 256;

// A place between two texels, and how many steps it is from the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    texels: [u32; 2],
    steps: u32,
}

impl Sample {
    pub(super) fn new(at: f32, side: u32) -> Self {
        let steps = ((at - 0.5) * STEPS as f32).round() as i32;
        let texel = |next: i32| (steps.div_euclid(STEPS as i32) + next).clamp(0, side as i32 - 1);
        Self {
            texels: [texel(0) as u32, texel(1) as u32],
            steps: steps.rem_euclid(STEPS as i32) as u32,
        }
    }
}

// The channels of a texel times `STEPS`.
type Channels = [u16; 4];

#[derive(Default)]
struct Stretched {
    row: Option<u32>,
    colors: Vec<Channels>,
}

pub(super) struct Rows<'a> {
    texels: &'a [u32],
    width: usize,
    columns: &'a [Sample],
    first_as_it_is: Option<usize>,
    stretched: [Stretched; 2],
    mixed: Vec<u32>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(texels: &'a [u32], width: usize, columns: &'a [Sample]) -> Self {
        let first = columns.first().map_or(0, |column| column.texels[0]);
        let mut wanted = (first..).zip(columns);
        let is_as_it_is =
            wanted.all(|(texel, column)| column.steps == 0 && column.texels[0] == texel);
        Self {
            texels,
            width,
            columns,
            first_as_it_is: is_as_it_is.then_some(first as usize),
            stretched: Default::default(),
            mixed: Vec::new(),
        }
    }

    fn texels_of(&self, row: u32) -> &'a [u32] {
        &self.texels[row as usize * self.width..][..self.width]
    }

    pub(super) fn at(&mut self, line: Sample) -> &[u32] {
        if let Some(first) = self.first_as_it_is.filter(|_| line.steps == 0) {
            return &self.texels_of(line.texels[0])[first..][..self.columns.len()];
        }
        if self.stretched[0].row != Some(line.texels[0]) {
            self.stretched.swap(0, 1);
        }
        for (at, row) in line.texels.into_iter().enumerate() {
            if self.stretched[at].row != Some(row) {
                let texels = self.texels_of(row);
                let stretched = &mut self.stretched[at];
                stretched.row = Some(row);
                stretched.colors.clear();
                let colors = self.columns.iter().map(|column| stretch(texels, *column));
                stretched.colors.extend(colors);
            }
        }
        let [above, below] = self
            .stretched
            .each_ref()
            .map(|row| row.colors.as_flattened());
        self.mixed.resize(self.columns.len(), 0);
        let (near, far) = (STEPS - line.steps, line.steps);
        let pairs = above
            .as_chunks::<4>()
            .0
            .iter()
            .zip(below.as_chunks::<4>().0);
        for (mixed, (above, below)) in self.mixed.iter_mut().zip(pairs) {
            let [r, b, g, a]: [u32; 4] = std::array::from_fn(|channel| {
                let sum = u32::from(above[channel]) * near + u32::from(below[channel]) * far;
                (sum + STEPS * STEPS / 2) >> 16
            });
            *mixed = r | g << 8 | b << 16 | a << 24;
        }
        &self.mixed
    }
}

fn stretch(texels: &[u32], column: Sample) -> Channels {
    let [left, right] = column.texels.map(|at| texels[at as usize]);
    let (near, far) = (STEPS - column.steps, column.steps);
    let pair =
        |shift: u32| ((left >> shift) & EVEN_BYTES) * near + ((right >> shift) & EVEN_BYTES) * far;
    let (even, odd) = (pair(0), pair(8));
    [
        even as u16,
        (even >> 16) as u16,
        odd as u16,
        (odd >> 16) as u16,
    ]
}
