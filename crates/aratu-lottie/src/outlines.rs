//! The outlines of ellipses, rectangles and stars. Each starts where the format says, which a trim shows.

use std::f32::consts::{FRAC_PI_2, PI};

use aratu_vector::Point;

use crate::bezier::{Bezier, Corner};
use crate::model::{Ellipse, Rectangle, Star};

const ROUND: f32 = 0.551_915;
const MOST_POINTS: f32 = 1_000.0;

fn turned(outline: Bezier, is_reversed: bool) -> Bezier {
    if is_reversed {
        outline.reversed()
    } else {
        outline
    }
}

fn closed(corners: Vec<Corner>) -> Bezier {
    Bezier {
        corners,
        is_closed: true,
    }
}

fn corner_with(at: Point, before: Point, after: Point) -> Corner {
    let beside = |by: Point| [at[0] + by[0], at[1] + by[1]];
    Corner {
        at,
        before: beside(before),
        after: beside(after),
    }
}

impl Ellipse {
    pub(crate) fn outline(&self, time: f32) -> Bezier {
        let [x, y] = self.center.value(time);
        let [wide, tall] = self.size.value(time).map(|side| side / 2.0);
        let (across, down) = (wide * ROUND, tall * ROUND);
        let corners = vec![
            corner_with([x, y - tall], [-across, 0.0], [across, 0.0]),
            corner_with([x + wide, y], [0.0, -down], [0.0, down]),
            corner_with([x, y + tall], [across, 0.0], [-across, 0.0]),
            corner_with([x - wide, y], [0.0, down], [0.0, -down]),
        ];
        turned(closed(corners), self.is_reversed)
    }
}

impl Rectangle {
    pub(crate) fn outline(&self, time: f32) -> Bezier {
        let [x, y] = self.center.value(time);
        let [wide, tall] = self.size.value(time).map(|side| side / 2.0);
        let radius = self.radius.value(time).min(wide.abs()).min(tall.abs());
        let (left, right, top, bottom) = (x - wide, x + wide, y - tall, y + tall);
        if radius <= 0.0 {
            let corners = [[right, top], [right, bottom], [left, bottom], [left, top]];
            return turned(closed(corners.map(Corner::sharp).into()), self.is_reversed);
        }
        let (none, round) = ([0.0; 2], radius * ROUND);
        let corners = vec![
            corner_with([right, top + radius], [0.0, -round], none),
            corner_with([right, bottom - radius], none, [0.0, round]),
            corner_with([right - radius, bottom], [round, 0.0], none),
            corner_with([left + radius, bottom], none, [-round, 0.0]),
            corner_with([left, bottom - radius], [0.0, round], none),
            corner_with([left, top + radius], none, [0.0, -round]),
            corner_with([left + radius, top], [-round, 0.0], none),
            corner_with([right - radius, top], none, [round, 0.0]),
        ];
        turned(closed(corners), self.is_reversed)
    }
}

impl Star {
    pub(crate) fn outline(&self, time: f32) -> Bezier {
        let points = self.points.value(time).round().clamp(0.0, MOST_POINTS);
        let center = self.center.value(time);
        let first = self.rotation.value(time).to_radians() - FRAC_PI_2;
        let half = PI / points.max(1.0);
        let corner = |[radius, roundness]: [f32; 2], angle: f32| {
            let (sin, cos) = angle.sin_cos();
            let handle = radius * roundness * half / 2.0;
            let at = [center[0] + radius * cos, center[1] + radius * sin];
            corner_with(
                at,
                [handle * sin, -handle * cos],
                [-handle * sin, handle * cos],
            )
        };
        let outer = self.outer.each_ref().map(|prop| prop.value(time));
        let inner = self.inner.as_ref();
        let inner = inner.map(|inner| inner.each_ref().map(|prop| prop.value(time)));
        let corners = (0..points as u32).flat_map(|at| {
            let angle = first + 2.0 * half * at as f32;
            let inner = inner.map(|inner| corner(inner, angle + half));
            [Some(corner(outer, angle)), inner].into_iter().flatten()
        });
        turned(closed(corners.collect()), self.is_reversed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::Prop;

    fn around(outline: &Bezier) -> [Point; 2] {
        let mut segments = outline
            .segments()
            .flat_map(|segment| [0.0, 0.25, 0.5, 0.75, 1.0].map(|part| segment.at(part)));
        let first = segments.next().expect("a point");
        segments.fold([first; 2], |[low, high], at| {
            [
                [low[0].min(at[0]), low[1].min(at[1])],
                [high[0].max(at[0]), high[1].max(at[1])],
            ]
        })
    }

    #[test]
    fn a_rectangle_begins_at_its_top_right_and_goes_down() {
        let rectangle = |radius| Rectangle {
            center: Prop::Still([10.0, 10.0]),
            size: Prop::Still([20.0, 10.0]),
            radius: Prop::Still(radius),
            is_reversed: false,
        };
        let sharp = rectangle(0.0).outline(0.0);
        assert_eq!(sharp.corners[0].at, [20.0, 5.0]);
        assert_eq!(sharp.corners[1].at, [20.0, 15.0]);
        let round = rectangle(99.0).outline(0.0);
        assert_eq!(round.corners[0].at, [20.0, 10.0], "as round as it can be");
        assert_eq!(around(&round), [[0.0, 5.0], [20.0, 15.0]]);
    }

    #[test]
    fn a_star_has_its_points_on_two_circles_and_a_polygon_on_one() {
        let star = |inner| Star {
            center: Prop::Still([0.0, 0.0]),
            points: Prop::Still(5.0),
            rotation: Prop::Still(0.0),
            outer: [Prop::Still(10.0), Prop::Still(0.0)],
            inner,
            is_reversed: false,
        };
        let five = star(Some([Prop::Still(4.0), Prop::Still(0.0)])).outline(0.0);
        let away: Vec<_> = five
            .corners
            .iter()
            .map(|corner| corner.at[0].hypot(corner.at[1]))
            .collect();
        assert_eq!(away.len(), 10);
        assert!((away[0] - 10.0).abs() < 1e-4 && (away[1] - 4.0).abs() < 1e-4);
        assert!(
            (five.corners[0].at[1] + 10.0).abs() < 1e-4,
            "the first is on top"
        );
        assert!(five.corners[1].at[0] > 0.0, "and it goes to the right");
        assert_eq!(star(None).outline(0.0).corners.len(), 5);
    }
}
