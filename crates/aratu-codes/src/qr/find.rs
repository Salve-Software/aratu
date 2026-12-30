use super::QrGrid;
use super::finders::{CENTER_TO_EDGE, Finder, corners_among, finders_in};
use super::perspective::Perspective;
use super::read::read;
use super::version::{LAST, size_of};
use crate::scan::{Image, Point, Runs, length, offset, vector};

const MOST_TRIES: usize = 12;
// A blurred code may be read once a part of what is beside each module is taken out of it.
const SHARPENING: [f32; 3] = [0.0, 0.25, 0.55];
const MODULES_AROUND: usize = 4;
const LEAST_TIMING: f32 = 0.75;
const LEAST_TIMING_AT_FIRST: f32 = 0.65;
const ALIGNMENT_FROM_END: f32 = 6.5;
const RUNS_OF_FINDERS: usize = 2;

pub(crate) fn find(image: Image) -> Vec<String> {
    let mut finders = finders_in(image);
    let mut found = Vec::new();
    let mut tries = 0;
    let mut corners = corners_among(&finders, MOST_TRIES).into_iter();
    while let Some(those) = corners.next()
        && tries < MOST_TRIES
    {
        tries += 1;
        if let Some(text) = Corners::of(image, those).and_then(|corners| corners.read()) {
            finders.retain(|finder| those.iter().all(|corner| corner.center != finder.center));
            if !found.contains(&text) {
                found.push(text);
            }
            corners = corners_among(&finders, MOST_TRIES).into_iter();
        }
    }
    found
}

// The finders are the one between the others, the one to its right and the one below. A step is as long as a module.
struct Corners<'a> {
    image: Image<'a>,
    finders: [Finder; 3],
    steps: [[Point; 2]; 3],
}

impl<'a> Corners<'a> {
    fn of(image: Image<'a>, finders: [Finder; 3]) -> Option<Self> {
        let [corner, right, below] = finders.map(|finder| finder.center);
        let ways = [vector(corner, right), vector(corner, below)];
        let steps = |finder: Finder| {
            let [across, down] = ways.map(|way| {
                let (_, module) = finder.measured(image, way)?;
                Some(way.map(|side| side / length(way) * module))
            });
            Some([across?, down?])
        };
        let [corner, right, below] = finders.map(steps);
        Some(Self {
            image,
            finders,
            steps: [corner?, right?, below?],
        })
    }

    fn read(&self) -> Option<String> {
        self.grids().find_map(|grid| read(&grid))
    }

    fn grids(&self) -> impl Iterator<Item = QrGrid> {
        let views = self
            .sizes()
            .into_iter()
            .map(|size| (size, self.perspective(size)));
        let views = views.filter(|(size, view)| self.has_timing(view, *size));
        views.flat_map(move |(size, view)| {
            let samples = self.samples(&self.aligned(view, size), size);
            let sharpened = SHARPENING.map(|amount| sharpened(&samples, size, amount));
            let grids = sharpened
                .into_iter()
                .map(move |samples| self.grid(&samples, size));
            grids.filter(|grid| share_of_right_timing(grid) >= LEAST_TIMING)
        })
    }

    fn sizes(&self) -> Vec<usize> {
        let version_of = |size: f32| ((size - 17.0) / 4.0).round() as isize;
        let nearly = version_of(self.measured_size());
        let is_near = |size: &usize| {
            size % 4 == 1 && (version_of(*size as f32) - nearly).abs() <= 1 + nearly / 5
        };
        let [across, down] = [1, 2].map(|other| self.size_by_timing(other).filter(is_near));
        if let Some(size) = across.or(down)
            && down.is_none_or(|other| other == size)
        {
            return vec![size];
        }
        let versions = [0, 1, -1].map(|more| nearly + more);
        let versions = versions
            .into_iter()
            .filter(|version| (1..=LAST as isize).contains(version));
        versions.map(|version| size_of(version as usize)).collect()
    }

    fn measured_size(&self) -> f32 {
        let modules_to = |other: usize| {
            let way = vector(self.finders[0].center, self.finders[other].center);
            let [here, there] = [0, other].map(|finder| length(self.steps[finder][other - 1]));
            length(way) / here.midpoint(there)
        };
        modules_to(1).midpoint(modules_to(2)) + CENTER_TO_EDGE * 2.0
    }

    fn size_by_timing(&self, other: usize) -> Option<usize> {
        let on_timing = |finder: usize| {
            offset(
                self.finders[finder].center,
                self.steps[finder][2 - other],
                3.0,
            )
        };
        let (from, to) = (on_timing(0), on_timing(other));
        let module = [0, other].map(|finder| length(self.steps[finder][other - 1]));
        let module = module[0].min(module[1]);
        let count = (length(vector(from, to)) * (4.0 / module).clamp(1.0, 2.5)) as usize;
        let step = vector(from, to).map(|side| side / count as f32);
        let runs = Runs::of(
            self.image,
            &self.image.along(from, step, count, module * 0.2),
        );
        let modules = (runs.edges.len() - 1).checked_sub(RUNS_OF_FINDERS)?;
        (runs.is_dark(0) == self.finders[0].is_dark && modules > 5).then_some(modules + 14)
    }

    // A module that is further away looks smaller, which tells where the corner without a finder is.
    fn perspective(&self, size: usize) -> Perspective {
        let [corner, right, below] = self.finders.map(|finder| finder.center);
        let depth = |other: usize| {
            let [here, there] = [0, other].map(|finder| length(self.steps[finder][other - 1]));
            (here / there).sqrt()
        };
        let (at_right, at_below) = (depth(1), depth(2));
        let fourth = [0, 1].map(|axis| {
            let sum = right[axis] * at_right + below[axis] * at_below - corner[axis];
            sum / (at_right + at_below - 1.0)
        });
        let far = size as f32 - CENTER_TO_EDGE;
        self.perspective_by([far; 2], fourth, size)
    }

    fn perspective_by(&self, module: Point, seen: Point, size: usize) -> Perspective {
        let (near, far) = (CENTER_TO_EDGE, size as f32 - CENTER_TO_EDGE);
        let [corner, right, below] = self.finders.map(|finder| finder.center);
        let from = [[near; 2], [far, near], module, [near, far]];
        Perspective::between(from, [corner, right, seen, below])
    }

    fn has_timing(&self, view: &Perspective, size: usize) -> bool {
        let modules = (8..size - 8).flat_map(|at| [[at, 6], [6, at]]);
        let samples = modules.map(|module| {
            let center = module.map(|it| it as f32 + 0.5);
            (
                module[0] % 2 == module[1] % 2,
                self.image.sample(view.map(center)),
            )
        });
        let samples: Vec<(bool, f32)> = samples.collect();
        let mean = samples.iter().map(|(_, sample)| sample).sum::<f32>() / samples.len() as f32;
        let is_right = |(is_dark, sample): &&(bool, f32)| {
            (*sample < mean) == (*is_dark == self.finders[0].is_dark)
        };
        let right = samples.iter().filter(is_right).count();
        right as f32 > samples.len() as f32 * LEAST_TIMING_AT_FIRST
    }

    fn aligned(&self, view: Perspective, size: usize) -> Perspective {
        if size == size_of(1) {
            return view;
        }
        let center = [size as f32 - ALIGNMENT_FROM_END; 2];
        let sample = |module: Point| self.image.sample(view.map(module));
        let sign = if self.finders[0].is_dark { 1.0 } else { -1.0 };
        let contrast = (sample([1.5, CENTER_TO_EDGE]) - sample([CENTER_TO_EDGE; 2])) * sign;
        let likeness = |moved: Point| {
            let (mut dark, mut light) = (0.0, 0.0);
            for at in 0..25 {
                let from_center = [at % 5, at / 5].map(|it| it as f32 - 2.0);
                let sample = sample(offset(offset(center, moved, 1.0), from_center, 1.0));
                if from_center[0].abs().max(from_center[1].abs()) == 1.0 {
                    light += sample / 8.0;
                } else {
                    dark += sample / 17.0;
                }
            }
            (light - dark) * sign
        };
        let around = |middle: Point, step: f32, steps: i32| -> Vec<(f32, Point)> {
            let steps = (-steps..=steps).flat_map(|y| (-steps..=steps).map(move |x| [x, y]));
            let moved = steps.map(|steps| offset(middle, steps.map(|it| it as f32), step));
            moved.map(|moved| (likeness(moved), moved)).collect()
        };
        let reach = (size / 5).clamp(6, 16) as i32;
        let (_, near) = best(&around([0.0; 2], 0.5, reach));
        let samples = around(near, 0.125, 6);
        let (likeness, _) = best(&samples);
        if likeness < contrast * 0.5 {
            return view;
        }
        let moved = centroid(&samples, likeness * 0.9);
        self.perspective_by(center, view.map(offset(center, moved, 1.0)), size)
    }

    fn samples(&self, view: &Perspective, size: usize) -> Vec<f32> {
        let modules = (0..size * size).map(|at| [at % size, at / size].map(|it| it as f32 + 0.5));
        let near = [
            [0.0, 0.0],
            [0.2, 0.2],
            [-0.2, 0.2],
            [0.2, -0.2],
            [-0.2, -0.2],
        ];
        let mean = |center: Point| {
            let samples = near.map(|moved| self.image.sample(view.map(offset(center, moved, 1.0))));
            samples.iter().sum::<f32>() / samples.len() as f32
        };
        modules.map(mean).collect()
    }

    fn grid(&self, samples: &[f32], size: usize) -> QrGrid {
        let columns = size + 1;
        let mut sums = vec![0.0; columns * columns];
        for (at, sample) in samples.iter().enumerate() {
            let index = (at / size + 1) * columns + at % size + 1;
            sums[index] =
                sample + sums[index - 1] + sums[index - columns] - sums[index - columns - 1];
        }
        let mut grid = QrGrid::empty(size);
        for (at, sample) in samples.iter().enumerate() {
            let module = [at % size, at / size];
            let [[left, right], [top, bottom]] = module.map(|it| {
                [
                    it.saturating_sub(MODULES_AROUND),
                    (it + MODULES_AROUND + 1).min(size),
                ]
            });
            let sum = |x: usize, y: usize| sums[y * columns + x];
            let sum = sum(right, bottom) - sum(left, bottom) - sum(right, top) + sum(left, top);
            let mean = sum / ((right - left) * (bottom - top)) as f32;
            grid.set(module, (*sample < mean) == self.finders[0].is_dark);
        }
        grid
    }
}

fn best(samples: &[(f32, Point)]) -> (f32, Point) {
    let best = samples
        .iter()
        .max_by(|one, other| one.0.total_cmp(&other.0));
    best.copied().unwrap_or_default()
}

fn centroid(samples: &[(f32, Point)], least: f32) -> Point {
    let (mut weights, mut sum) = (0.0, [0.0; 2]);
    for (likeness, point) in samples {
        let weight = (likeness - least).max(0.0);
        weights += weight;
        sum = offset(sum, *point, weight);
    }
    sum.map(|side| side / weights)
}

fn sharpened(samples: &[f32], size: usize, amount: f32) -> Vec<f32> {
    let along = |samples: &[f32], stride: usize| -> Vec<f32> {
        let sharpened = samples.iter().enumerate().map(|(at, sample)| {
            let place = at / stride % size;
            let before = if place == 0 {
                *sample
            } else {
                samples[at - stride]
            };
            let after = if place == size - 1 {
                *sample
            } else {
                samples[at + stride]
            };
            sample + amount * (2.0 * sample - before - after)
        });
        sharpened.collect()
    };
    along(&along(samples, 1), size)
}

fn share_of_right_timing(grid: &QrGrid) -> f32 {
    let along = 8..grid.size() - 8;
    let modules = along.clone().flat_map(|at| [([at, 6], at), ([6, at], at)]);
    let right = modules.filter(|(module, at)| grid.is_dark(*module) == at.is_multiple_of(2));
    right.count() as f32 / (2 * along.len()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Chance, Look, Picture, STRAIGHT, dark_modules};

    fn wrong_modules(text: &str, look: Look) -> usize {
        let grid = QrGrid::new(text).expect("a code");
        let is_dark = dark_modules(grid.size(), |module| grid.is_dark(module));
        let side = (grid.size() as f32 * look.pixels_in_module * 1.7) as usize;
        let picture = Picture::take([side; 2], look, &mut Chance::new(2), is_dark);
        let image = Image::new(picture.luma());
        let corners = corners_among(&finders_in(image), 1).into_iter();
        let mut corners = corners.filter_map(|corners| Corners::of(image, corners));
        let seen = corners.find_map(|corners| corners.grids().next());
        let seen = seen.expect("a code is seen");
        assert_eq!(seen.size(), grid.size());
        let modules = (0..grid.size().pow(2)).map(|at| [at % grid.size(), at / grid.size()]);
        modules
            .filter(|module| seen.is_dark(*module) != grid.is_dark(*module))
            .count()
    }

    #[test]
    fn each_module_of_a_code_is_seen_as_it_is() {
        for (letters, turn) in [
            (9, 0.0),
            (20, 7.0),
            (60, 31.0),
            (200, 80.0),
            (500, 3.0),
            (1_300, 48.0),
        ] {
            let text = "https://tide.example/harbors/"
                .chars()
                .cycle()
                .take(letters);
            let text: String = text.collect();
            let look = Look { turn, ..STRAIGHT };
            assert_eq!(wrong_modules(&text, look), 0, "{letters} letters, straight");
            let aslant = Look {
                lean: [1.2, 0.8],
                blur: 0.4,
                noise: 5.0,
                ..look
            };
            assert_eq!(
                wrong_modules(&text, aslant),
                0,
                "{letters} letters, from the side"
            );
        }
    }
}
