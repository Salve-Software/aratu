//! Rows of an image as wide as they are shown. Each one is stretched once, for the row of pixels
//! that follows is between the same two or the next ones.

use std::ops::Range;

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

type FourOf16Bits = u64;

fn widened(texel: u32) -> FourOf16Bits {
    let four = u64::from(texel);
    let two_and_two = (four | four << 16) & 0x0000_ffff_0000_ffff;
    (two_and_two | two_and_two << 8) & 0x00ff_00ff_00ff_00ff
}

#[derive(Clone, Copy, Default)]
struct Column {
    texel: u32,
    steps_to_next: u32,
}

#[derive(Default)]
struct Stretched {
    row: Option<u32>,
    colors: Vec<FourOf16Bits>,
}

pub(super) struct Rows<'a> {
    texels: &'a [u32],
    width: usize,
    wanted: Range<usize>,
    columns: Vec<Column>,
    is_as_it_is: bool,
    widened: Vec<FourOf16Bits>,
    stretched: [Stretched; 2],
    mixed: Vec<u32>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(texels: &'a [u32], width: usize, samples: &[Sample]) -> Self {
        let first = samples.first().map_or(0, |sample| sample.texels[0]);
        let last = samples.last().map_or(0, |sample| sample.texels[1]);
        let columns = samples.iter().map(|sample| {
            let [left, right] = sample.texels.map(|texel| texel - first);
            Column {
                texel: left,
                steps_to_next: if left == right { 0 } else { sample.steps },
            }
        });
        let columns: Vec<Column> = columns.collect();
        let mut wanted = (0..).zip(&columns);
        let is_as_it_is =
            wanted.all(|(at, column)| column.steps_to_next == 0 && column.texel == at);
        Self {
            texels,
            width,
            wanted: first as usize..last as usize + 1,
            columns,
            is_as_it_is,
            widened: Vec::new(),
            stretched: Default::default(),
            mixed: Vec::new(),
        }
    }

    fn texels_of(&self, row: u32) -> &'a [u32] {
        &self.texels[row as usize * self.width..][self.wanted.clone()]
    }

    pub(super) fn at(&mut self, line: Sample) -> &[u32] {
        if self.is_as_it_is && line.steps == 0 {
            return &self.texels_of(line.texels[0])[..self.columns.len()];
        }
        if self.stretched[0].row != Some(line.texels[0]) {
            self.stretched.swap(0, 1);
        }
        for (at, row) in line.texels.into_iter().enumerate() {
            if self.stretched[at].row != Some(row) {
                let texels = self.texels_of(row);
                self.widened.clear();
                self.widened.extend(texels.iter().copied().map(widened));
                self.widened.push(0);
                let stretched = &mut self.stretched[at];
                stretched.row = Some(row);
                stretched.colors.clear();
                let colors = self.columns.iter().map(|column| {
                    let [left, right] = self.widened[column.texel as usize..][..2] else {
                        return 0;
                    };
                    let far = u64::from(column.steps_to_next);
                    left * (u64::from(STEPS) - far) + right * far
                });
                stretched.colors.extend(colors);
            }
        }
        self.mixed.resize(self.columns.len(), 0);
        let rows = self.stretched.each_ref().map(|row| &row.colors[..]);
        mix(&mut self.mixed, rows, line.steps as u16);
        &self.mixed
    }
}

// The factors have 16 bits, for which there is an instruction that multiplies four channels at once.
fn mix(mixed: &mut [u32], rows: [&[FourOf16Bits]; 2], far: u16) {
    let near = STEPS as u16 - far;
    let [above, below]: [&[u16]; 2] = rows.map(bytemuck::cast_slice);
    let mixed: &mut [u8] = bytemuck::cast_slice_mut(mixed);
    for (mixed, (above, below)) in mixed.iter_mut().zip(above.iter().zip(below)) {
        let near = u32::from(*above) * u32::from(near);
        let far = u32::from(*below) * u32::from(far);
        *mixed = ((near + far + STEPS * STEPS / 2) >> 16) as u8;
    }
}
