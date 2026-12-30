//! Finder patterns: the squares in three of the corners of a code.

use crate::scan::{Image, Point, Runs, length, offset, vector};

const ROWS_BETWEEN: usize = 3;
const MOST_FINDERS: usize = 24;
const STEPS_IN_PIXEL: f32 = 2.0;
const MODULES_TO_EACH_SIDE: f32 = 7.0;
const OTHER_WAYS: [Point; 6] = [
    [2.4, 1.0],
    [1.0, 1.0],
    [1.0, 2.4],
    [-1.0, 2.4],
    [-1.0, 1.0],
    [-2.4, 1.0],
];
pub(super) const CENTER_TO_EDGE: f32 = 3.5;

#[derive(Clone, Copy, Debug)]
pub(super) struct Finder {
    pub center: Point,
    pub module: f32,
    pub is_dark: bool,
    rows: usize,
}

pub(super) fn finders_in(image: Image) -> Vec<Finder> {
    let mut finders: Vec<Finder> = Vec::new();
    let (mut line, mut runs) = (Vec::new(), Runs::default());
    for y in (1..image.luma.height.saturating_sub(1)).step_by(ROWS_BETWEEN) {
        image.along_row(y, &mut line);
        runs.read(image, &line);
        for (at, edges) in runs.edges.array_windows().enumerate() {
            let Some(module) = module_of(edges) else {
                continue;
            };
            let seen = Finder {
                center: [edges[2].midpoint(edges[3]) + 0.5, y as f32 + 0.5],
                module,
                is_dark: runs.is_dark(at),
                rows: 1,
            };
            if let Some(known) = finders.iter_mut().find(|finder| finder.has_row_of(&seen)) {
                known.rows += 1;
            } else {
                finders.extend(seen.verified(image));
            }
        }
    }
    finders.sort_by_key(|finder| std::cmp::Reverse(finder.rows));
    finders.truncate(MOST_FINDERS);
    finders
}

fn module_of(edges: &[f32; 6]) -> Option<f32> {
    let module = (edges[5] - edges[0]) / 7.0;
    let is_like = |(at, modules): (usize, f32)| {
        let length = edges[at + 1] - edges[at];
        (length - modules * module).abs() < 0.5 * modules * module
    };
    let ratios = [1.0, 1.0, 3.0, 1.0, 1.0].into_iter().enumerate();
    (module > 1.0 && ratios.clone().all(is_like)).then_some(module)
}

impl Finder {
    fn has_row_of(&self, seen: &Self) -> bool {
        let [x, y] = vector(self.center, seen.center).map(f32::abs);
        self.is_dark == seen.is_dark && x < self.module * 1.5 && y < self.module * 2.5
    }

    // Each line through the center of a finder has the same ratios. What only looks like one has them on a few.
    fn verified(self, image: Image) -> Option<Self> {
        let centered = |finder: Self, way: Point| {
            let (center, module) = finder.measured(image, way)?;
            Some(Self {
                center,
                module,
                ..finder
            })
        };
        let down = centered(self, [0.0, 1.0])?;
        let across = centered(down, [1.0, 0.0])?;
        let down = centered(across, [0.0, 1.0])?;
        let finder = Self {
            module: across.module.midpoint(down.module),
            ..down
        };
        let same = OTHER_WAYS
            .iter()
            .filter(|way| finder.measured(image, **way).is_some());
        (same.count() >= OTHER_WAYS.len() - 1).then_some(finder)
    }

    pub(super) fn measured(&self, image: Image, way: Point) -> Option<(Point, f32)> {
        let step = way.map(|side| side / length(way) / STEPS_IN_PIXEL);
        let middle = (self.module * MODULES_TO_EACH_SIDE * STEPS_IN_PIXEL).ceil();
        let start = offset(self.center, step, -middle);
        let runs = Runs::of(
            image,
            &image.along(start, step, 2 * middle as usize + 1, 0.8),
        );
        let mut spans = runs.edges.array_windows();
        let run = spans.position(|[from, to]| (*from..*to).contains(&middle))?;
        let edges = runs.edges.get(run.checked_sub(2)?..)?.first_chunk()?;
        let module = module_of(edges).filter(|_| runs.is_dark(run) == self.is_dark)?;
        let center = offset(start, step, edges[2].midpoint(edges[3]));
        Some((center, module / STEPS_IN_PIXEL))
    }
}

pub(super) fn corners_among(finders: &[Finder], most: usize) -> Vec<[Finder; 3]> {
    let mut all = Vec::new();
    for (at, one) in finders.iter().enumerate() {
        for (next, other) in finders.iter().enumerate().skip(at + 1) {
            for third in &finders[next + 1..] {
                all.extend(corners_of([*one, *other, *third]));
            }
        }
    }
    all.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    all.truncate(most);
    all.into_iter().map(|(_, corners)| corners).collect()
}

fn corners_of(finders: [Finder; 3]) -> Option<(f32, [Finder; 3])> {
    let distance =
        |one: usize, other: usize| length(vector(finders[one].center, finders[other].center));
    let opposite = [distance(1, 2), distance(0, 2), distance(0, 1)];
    let corner = (0..3).max_by(|one, other| opposite[*one].total_cmp(&opposite[*other]))?;
    let [one, other] = [(corner + 1) % 3, (corner + 2) % 3];
    let (across, down, diagonal) = (opposite[other], opposite[one], opposite[corner]);
    let module = finders.iter().map(|finder| finder.module).sum::<f32>() / 3.0;
    let unlike = finders
        .iter()
        .map(|finder| (finder.module / module - 1.0).abs())
        .sum::<f32>();
    let uneven = (across / down).ln().abs();
    let skewed = (diagonal * diagonal / (across * across + down * down) - 1.0).abs();
    let is_code = across.min(down) > 9.0 * module
        && unlike < 1.0
        && uneven < 0.7
        && skewed < 0.45
        && finders
            .iter()
            .all(|finder| finder.is_dark == finders[0].is_dark);
    let (corner, one, other) = (finders[corner], finders[one], finders[other]);
    let [x, y] = vector(corner.center, one.center);
    let [other_x, other_y] = vector(corner.center, other.center);
    let clockwise = if x * other_y > y * other_x {
        [corner, one, other]
    } else {
        [corner, other, one]
    };
    is_code.then_some((unlike + uneven + skewed, clockwise))
}
