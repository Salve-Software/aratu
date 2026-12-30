//! Scan lines: how bright an image is along a line, and where on it dark and light change.

use crate::Luma;

pub(crate) type Point = [f32; 2];
// In quarters of what a pixel says.
pub(crate) type Brightness = u16;

const STEPS_OF_CONTRAST: usize = 40;
const EDGE_IN_CONTRAST: Brightness = 5;
const LEAST_EDGE: Brightness = 4 * 13;
const MOST_NOISE: Brightness = 4 * 40;
const NOISE_BELOW_EDGE: f32 = 2.0;
const ROWS_BETWEEN_NOISE: usize = 16;
const QUARTILE_OF_DEVIATION: f32 = 0.32;
const STEPS_OF_SHADE: Brightness = 24;
const STEPS_BESIDE_EDGE: usize = 10;

pub(crate) fn offset([x, y]: Point, [dx, dy]: Point, times: f32) -> Point {
    [x + dx * times, y + dy * times]
}

pub(crate) fn vector(from: Point, to: Point) -> Point {
    [to[0] - from[0], to[1] - from[1]]
}

pub(crate) fn length([x, y]: Point) -> f32 {
    x.hypot(y)
}

#[derive(Clone, Copy)]
pub(crate) struct Image<'a> {
    pub luma: Luma<'a>,
    least_edge: Brightness,
}

impl<'a> Image<'a> {
    pub(crate) fn new(luma: Luma<'a>) -> Self {
        let noise = (noise_deviation(luma) * NOISE_BELOW_EDGE) as Brightness;
        Self {
            luma,
            least_edge: noise.clamp(LEAST_EDGE, MOST_NOISE),
        }
    }

    pub(crate) fn size(self) -> Point {
        [self.luma.width as f32, self.luma.height as f32]
    }

    pub(crate) fn sample(self, [x, y]: Point) -> f32 {
        let Luma { width, height, .. } = self.luma;
        let x = (x - 0.5).clamp(0.0, width as f32 - 1.0);
        let y = (y - 0.5).clamp(0.0, height as f32 - 1.0);
        let (left, top) = (x as usize, y as usize);
        let (x, y) = (x - left as f32, y - top as f32);
        let right = (left + 1).min(width - 1);
        let in_row = |row: usize| {
            let row = self.luma.row(row);
            let [left, right] = [row[left], row[right]].map(f32::from);
            left + (right - left) * x
        };
        let above = in_row(top);
        above + (in_row((top + 1).min(height - 1)) - above) * y
    }

    pub(crate) fn along(
        self,
        from: Point,
        step: Point,
        count: usize,
        spread: f32,
    ) -> Vec<Brightness> {
        let [dx, dy] = step.map(|side| side / length(step) * spread);
        let line = (0..count).map(|at| {
            let point = offset(from, step, at as f32);
            let samples = [-1.0, 0.0, 1.0].map(|side| self.sample(offset(point, [-dy, dx], side)));
            (samples.iter().sum::<f32>() * 4.0 / 3.0) as Brightness
        });
        line.collect()
    }

    pub(crate) fn along_row(self, y: usize, line: &mut Vec<Brightness>) {
        let [above, here, below] = [y - 1, y, y + 1].map(|y| self.luma.row(y));
        let rows = above.iter().zip(here).zip(below);
        line.clear();
        line.extend(rows.map(|((above, here), below)| {
            Brightness::from(*above) + 2 * Brightness::from(*here) + Brightness::from(*below)
        }));
    }
}

// From the calmest quarter of the second differences, as edges are among the others.
fn noise_deviation(luma: Luma) -> f32 {
    let mut histogram = [0_u32; 511];
    for y in (0..luma.height).step_by(ROWS_BETWEEN_NOISE) {
        for [before, here, after] in luma.row(y).array_windows() {
            let beside = i32::from(*before) + i32::from(*after);
            histogram[(2 * i32::from(*here) - beside).unsigned_abs() as usize] += 1;
        }
    }
    let quarter = histogram.iter().sum::<u32>() / 4;
    let mut below = 0;
    let quartile = histogram.iter().position(|count| {
        below += count;
        below > quarter
    });
    quartile.unwrap_or(0) as f32 * 4.0 / QUARTILE_OF_DEVIATION / 6.0_f32.sqrt()
}

#[derive(Default)]
pub(crate) struct Runs {
    pub begins_dark: bool,
    pub edges: Vec<f32>,
    ranges: Vec<[Brightness; 2]>,
    least_edge: Brightness,
}

#[derive(Clone, Copy)]
struct Extreme {
    at: usize,
    brightness: Brightness,
}

impl Runs {
    pub(crate) fn of(image: Image, line: &[Brightness]) -> Self {
        let mut runs = Self::default();
        runs.read(image, line);
        runs
    }

    pub(crate) fn is_dark(&self, run: usize) -> bool {
        self.begins_dark == run.is_multiple_of(2)
    }

    pub(crate) fn lengths(&self) -> impl Iterator<Item = f32> {
        self.edges.array_windows().map(|[from, to]| to - from)
    }

    pub(crate) fn read(&mut self, image: Image, line: &[Brightness]) {
        self.least_edge = image.least_edge;
        self.ranges.clear();
        self.ranges
            .extend(line.chunks(STEPS_OF_CONTRAST).map(range_of));
        self.edges.clear();
        self.edges.push(0.0);
        let first = Extreme {
            at: 0,
            brightness: line.first().copied().unwrap_or_default(),
        };
        let (mut darkest, mut brightest) = (first, first);
        let mut last = None;
        let mut is_dark = false;
        for (chunk, line_in_chunk) in line.chunks(STEPS_OF_CONTRAST).enumerate() {
            let least_edge = self.least_edge_in(chunk);
            let shade = least_edge / STEPS_OF_SHADE;
            for (at, brightness) in line_in_chunk.iter().enumerate() {
                let here = Extreme {
                    at: chunk * STEPS_OF_CONTRAST + at,
                    brightness: *brightness,
                };
                darkest.brightness = darkest.brightness.saturating_add(shade);
                brightest.brightness = brightest.brightness.saturating_sub(shade);
                if here.brightness <= darkest.brightness {
                    darkest = here;
                }
                if here.brightness >= brightest.brightness {
                    brightest = here;
                }
                let (fall, rise) = (
                    brightest.brightness - here.brightness,
                    here.brightness - darkest.brightness,
                );
                let falls = fall > least_edge && (last.is_none() || !is_dark);
                let rises = rise > least_edge && (last.is_none() || is_dark);
                if falls || rises {
                    let extreme = if falls { brightest.at } else { darkest.at };
                    match last {
                        Some(last) => self.edges.push(edge_between(line, last, extreme)),
                        None => self.begins_dark = rises,
                    }
                    (last, is_dark) = (Some(extreme), falls);
                    (darkest, brightest) = (here, here);
                }
            }
        }
        if let Some(last) = last {
            let extreme = if is_dark { darkest.at } else { brightest.at };
            self.edges.push(edge_between(line, last, extreme));
        }
        self.edges.push(line.len() as f32);
    }

    fn least_edge_in(&self, chunk: usize) -> Brightness {
        let near = &self.ranges[chunk.saturating_sub(1)..(chunk + 2).min(self.ranges.len())];
        let low = near.iter().map(|range| range[0]).min().unwrap_or(0);
        let high = near.iter().map(|range| range[1]).max().unwrap_or(0);
        ((high - low) / EDGE_IN_CONTRAST).max(self.least_edge)
    }
}

fn range_of(line: &[Brightness]) -> [Brightness; 2] {
    let ends = line.iter();
    ends.fold([Brightness::MAX, 0], |[low, high], it| {
        [low.min(*it), high.max(*it)]
    })
}

fn edge_between(line: &[Brightness], from: usize, to: usize) -> f32 {
    let edge = crossing(line, from, to, [line[from], line[to]]);
    if to - from <= STEPS_BESIDE_EDGE {
        return edge;
    }
    let at = edge as usize;
    let before = range_of(&line[at.saturating_sub(STEPS_BESIDE_EDGE).max(from)..=at]);
    let after = range_of(&line[(at + 1).min(to)..=(at + STEPS_BESIDE_EDGE).min(to)]);
    let rises = line[to] > line[from];
    let levels = if rises {
        [before[0], after[1]]
    } else {
        [before[1], after[0]]
    };
    crossing(line, from, to, levels)
}

fn crossing(line: &[Brightness], from: usize, to: usize, [level, other]: [Brightness; 2]) -> f32 {
    let middle = f32::from(level).midpoint(f32::from(other));
    let is_past = |at: &usize| (f32::from(line[*at]) > middle) == (other > level);
    let at = (from + 1..to).find(is_past).unwrap_or(to).max(1);
    let (before, here) = (f32::from(line[at - 1]), f32::from(line[at]));
    let part = if here == before {
        0.5
    } else {
        (middle - before) / (here - before)
    };
    at as f32 - 1.0 + part.clamp(0.0, 1.0)
}
