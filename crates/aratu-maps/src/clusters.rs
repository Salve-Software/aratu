//! Pins that would lie on each other, as one with their number. From one zoom to the next farther one they
//! only come together, so that a cluster that opens has in it what it stood for.

use rustc_hash::FxHashMap;

use crate::mercator::{Point, width_at};

const STEPS_IN_A_ZOOM: f64 = 2.0;
const NEAREST_ZOOM: f64 = 20.0;
const APART: f64 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cluster {
    pub(crate) first: usize,
    pub(crate) count: usize,
    pub(crate) point: Point,
    pub(crate) low: Point,
    pub(crate) high: Point,
}

impl Cluster {
    fn of_one(first: usize, point: Point) -> Self {
        Self {
            first,
            count: 1,
            point,
            low: point,
            high: point,
        }
    }

    fn join(&mut self, other: &Self) {
        let share = other.count as f64 / (self.count + other.count) as f64;
        let [across, down] = other.point.away_from(self.point);
        self.point = self.point.moved([across * share, down * share]);
        self.low.x = self.low.x.min(other.low.x);
        self.low.y = self.low.y.min(other.low.y);
        self.high.x = self.high.x.max(other.high.x);
        self.high.y = self.high.y.max(other.high.y);
        self.count += other.count;
        self.first = self.first.min(other.first);
    }
}

// The nearest zoom comes first, and each has a step less than the one before.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Clusters {
    steps: Vec<Vec<Cluster>>,
}

fn joined(clusters: &[Cluster], apart: f64) -> Vec<Cluster> {
    let cell = |point: Point| [point.x, point.y].map(|side| (side / apart).floor() as i64);
    let mut cells: FxHashMap<[i64; 2], Vec<usize>> = FxHashMap::default();
    for (at, cluster) in clusters.iter().enumerate() {
        cells.entry(cell(cluster.point)).or_default().push(at);
    }
    let mut is_taken = vec![false; clusters.len()];
    let mut joined = Vec::with_capacity(clusters.len());
    for (at, cluster) in clusters.iter().enumerate() {
        if std::mem::replace(&mut is_taken[at], true) {
            continue;
        }
        let ([x, y], mut whole) = (cell(cluster.point), *cluster);
        for around in (-1..=1).flat_map(|down| (-1..=1).map(move |across| [x + across, y + down])) {
            for other in cells.get(&around).into_iter().flatten() {
                let [across, down] = clusters[*other].point.away_from(cluster.point);
                if !is_taken[*other] && across.hypot(down) < apart {
                    is_taken[*other] = true;
                    whole.join(&clusters[*other]);
                }
            }
        }
        joined.push(whole);
    }
    joined
}

impl Clusters {
    pub(crate) fn of_none(points: &[Point]) -> Self {
        let points = points.iter().enumerate();
        let steps = vec![
            points
                .map(|(at, point)| Cluster::of_one(at, *point))
                .collect(),
        ];
        Self { steps }
    }

    pub(crate) fn new(points: &[Point]) -> Self {
        let Self { mut steps } = Self::of_none(points);
        for step in 1..=(NEAREST_ZOOM * STEPS_IN_A_ZOOM) as usize {
            let zoom = NEAREST_ZOOM - step as f64 / STEPS_IN_A_ZOOM;
            let last: &Vec<Cluster> = steps.last().expect("the pins themselves");
            let next = joined(last, APART / width_at(zoom));
            steps.push(next);
        }
        Self { steps }
    }

    pub(crate) fn at(&self, zoom: f64) -> &[Cluster] {
        let step = (NEAREST_ZOOM - zoom) * STEPS_IN_A_ZOOM;
        let step = (step.ceil().max(0.0) as usize).min(self.steps.len().saturating_sub(1));
        self.steps.get(step).map_or(&[], Vec::as_slice)
    }
}

pub(crate) fn step_of(zoom: f64) -> f64 {
    (zoom * STEPS_IN_A_ZOOM).floor() / STEPS_IN_A_ZOOM
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random(count: usize) -> Vec<Point> {
        let mut seed = 7_u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f64 / (1_u64 << 24) as f64
        };
        (0..count)
            .map(|_| Point {
                x: 0.36 + next() * 0.01,
                y: 0.57 + next() * 0.01,
            })
            .collect()
    }

    #[test]
    fn none_is_lost_and_none_is_counted_twice() {
        let clusters = Clusters::new(&random(3_000));
        for zoom in 0..=22 {
            let at_zoom = clusters.at(f64::from(zoom));
            let count: usize = at_zoom.iter().map(|cluster| cluster.count).sum();
            assert_eq!(count, 3_000, "at {zoom}");
        }
        assert_eq!(clusters.at(0.0).len(), 1);
        assert_eq!(clusters.at(22.0).len(), 3_000);
    }

    #[test]
    fn what_is_left_apart_is_not_on_each_other() {
        let clusters = Clusters::new(&random(500));
        for zoom in [8.0, 11.5, 13.7, 16.2] {
            let at_zoom = clusters.at(zoom);
            let mut nearest = f64::MAX;
            for (at, one) in at_zoom.iter().enumerate() {
                for other in &at_zoom[at + 1..] {
                    let [across, down] = one.point.away_from(other.point);
                    nearest = nearest.min(across.hypot(down) * width_at(zoom));
                }
            }
            assert!(nearest > APART / 2.0, "{nearest} points at {zoom}");
        }
    }

    #[test]
    fn a_cluster_that_opens_has_in_it_what_it_stood_for() {
        let clusters = Clusters::new(&random(1_000));
        for zoom in [9.0, 12.0, 14.0] {
            for cluster in clusters.at(zoom) {
                let is_inside = |other: &&Cluster| {
                    let (low, high) = (cluster.low, cluster.high);
                    let is_across = low.x <= other.low.x && other.high.x <= high.x;
                    is_across && low.y <= other.low.y && other.high.y <= high.y
                };
                let inside = clusters.at(zoom + 0.5).iter().filter(is_inside);
                let count: usize = inside.map(|other| other.count).sum();
                assert!(count >= cluster.count, "{count} of {}", cluster.count);
            }
        }
    }
}
