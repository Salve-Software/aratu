//! Lines with more points than there are columns of pixels: from where to where they are in each.

type Point = [f32; 2];

// Between which heights a line is in a column of pixels, as it goes through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Extent {
    pub(crate) x: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl Extent {
    fn new(column: f32, width: f32, y: f32) -> Self {
        Self {
            x: (column + 0.5) * width,
            top: y,
            bottom: y,
        }
    }

    fn add(&mut self, y: f32) {
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
    }
}

pub(crate) fn extents(points: impl IntoIterator<Item = Point>, width: f32) -> Vec<Extent> {
    let mut points = points.into_iter();
    let Some(mut from) = points.next() else {
        return Vec::new();
    };
    let mut column = (from[0] / width).floor();
    let (mut closed, mut open) = (Vec::new(), Extent::new(column, width, from[1]));
    for to in points {
        let last = (to[0] / width).floor();
        let way = (last - column).signum();
        while column != last {
            let side = (column + way.max(0.0)) * width;
            let part = (side - from[0]) / (to[0] - from[0]);
            let there = from[1] + (to[1] - from[1]) * part;
            open.add(there);
            column += way;
            closed.push(std::mem::replace(
                &mut open,
                Extent::new(column, width, there),
            ));
        }
        open.add(to[1]);
        from = to;
    }
    closed.push(open);
    if closed.len() > 1 && closed[0].x > closed[1].x {
        closed.reverse();
    }
    closed
}

// The outline of what a round pen draws as it goes through all of them.
pub(crate) fn drawn_through(extents: &[Extent], width: f32, pen: f32) -> Vec<Point> {
    let Some(first) = extents.first() else {
        return Vec::new();
    };
    let radius = pen / 2.0;
    let reach = (radius / width) as usize;
    let rises: Vec<f32> = (0..=reach)
        .map(|away| {
            let across = away as f32 * width;
            (radius * radius - across * across).sqrt()
        })
        .collect();
    let edge = |at: usize| {
        let near = at.saturating_sub(2 * reach)..(at + 1).min(extents.len());
        let ends = near.map(|other| {
            let rise = rises[(other + reach).abs_diff(at)];
            [extents[other].top - rise, extents[other].bottom + rise]
        });
        let ends = ends.reduce(|[top, bottom], [other_top, other_bottom]| {
            [top.min(other_top), bottom.max(other_bottom)]
        });
        let x = first.x + (at as f32 - reach as f32) * width;
        ends.map(|[top, bottom]| [[x, top], [x, bottom]])
    };
    let edges: Vec<[Point; 2]> = (0..extents.len() + 2 * reach).filter_map(edge).collect();
    let over = edges.iter().map(|[top, _]| *top);
    let under = edges.iter().rev().map(|[_, bottom]| *bottom);
    over.chain(under).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(x: f32, top: f32, bottom: f32) -> Extent {
        Extent { x, top, bottom }
    }

    #[test]
    fn a_line_is_in_each_column_that_it_goes_through() {
        let points = [[0.2, 5.0], [0.4, 9.0], [0.6, 4.0], [2.6, 8.0], [2.8, 1.0]];
        let through = [
            extent(0.5, 4.0, 9.0),
            extent(1.5, 4.8, 6.8),
            extent(2.5, 1.0, 8.0),
        ];
        let found = extents(points, 1.0);
        assert_eq!(found.len(), 3);
        for (found, expected) in found.iter().zip(through) {
            assert!((found.top - expected.top).abs() < 1e-4, "{found:?}");
            assert!((found.bottom - expected.bottom).abs() < 1e-4, "{found:?}");
        }
        let back = points.into_iter().rev();
        assert_eq!(extents(back, 1.0).len(), 3);
        assert_eq!(extents(points.into_iter().rev(), 1.0)[0].x, 0.5);
        assert!(extents([], 1.0).is_empty());
    }

    #[test]
    fn a_pen_draws_as_far_as_it_is_wide() {
        let dot = drawn_through(&[extent(10.5, 20.0, 20.0)], 1.0, 4.0);
        let sides = |side: usize| {
            let all = dot.iter().map(|point| point[side]);
            [
                all.clone().fold(f32::MAX, f32::min),
                all.fold(f32::MIN, f32::max),
            ]
        };
        assert_eq!([sides(0), sides(1)], [[8.5, 12.5], [18.0, 22.0]]);
        let flat: Vec<Extent> = (0..100).map(|at| extent(at as f32, 5.0, 5.0)).collect();
        let around = drawn_through(&flat, 1.0, 3.0);
        assert!(around[1..100].iter().all(|point| point[1] == 3.5));
    }

    #[test]
    fn a_long_line_has_as_many_places_as_columns() {
        let wave = |at: i32| [at as f32 / 100.0, (at as f32 * 0.37).sin() * 50.0];
        let found = extents((0..100_000).map(wave), 1.0);
        assert_eq!(found.len(), 1_000);
        assert!(
            found
                .iter()
                .all(|extent| extent.top < -49.0 && extent.bottom > 49.0)
        );
        assert!(drawn_through(&found, 1.0, 7.5).len() < 2_020);
    }
}
