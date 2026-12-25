use crate::Rect;

const LEAST_SCALE: f32 = 1e-4;

/// A linear map and a translation: `(a x + c y, b x + d y)` for the matrix `[a, b, c, d]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub matrix: [f32; 4],
    pub translate: [f32; 2],
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        matrix: [1.0, 0.0, 0.0, 1.0],
        translate: [0.0, 0.0],
    };

    /// Scales and rotates around `pivot`; the angle is clockwise.
    pub fn around(pivot: [f32; 2], by: f32, radians: f32) -> Self {
        Self::around_axes(pivot, [by, by], radians)
    }

    /// Like `around`, with a scale for what goes across and another for what goes down.
    pub fn around_axes(pivot: [f32; 2], [wider, taller]: [f32; 2], radians: f32) -> Self {
        let (sin, cos) = if radians == 0.0 {
            (0.0, 1.0)
        } else {
            radians.sin_cos()
        };
        let matrix = [cos * wider, sin * wider, -sin * taller, cos * taller];
        let [x, y] = pivot;
        let moved = [matrix[0] * x + matrix[2] * y, matrix[1] * x + matrix[3] * y];
        Self {
            matrix,
            translate: [x - moved[0], y - moved[1]],
        }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Returns the scale factor, exact when the scale is uniform.
    pub fn scale(&self) -> f32 {
        let [a, b, c, d] = self.matrix;
        (a * d - b * c).abs().sqrt()
    }

    /// Returns how many times as long something across and something down become.
    pub fn scale_axes(&self) -> [f32; 2] {
        let [a, b, c, d] = self.matrix;
        if b == 0.0 && c == 0.0 {
            return [a.abs(), d.abs()];
        }
        [a.hypot(b), c.hypot(d)]
    }

    /// Returns the smaller of the scales of both axes, and how many times as much each of them grows.
    pub fn least_scale(&self) -> (f32, [f32; 2]) {
        let [wider, taller] = self.scale_axes();
        let least = wider.min(taller).max(LEAST_SCALE);
        (
            least,
            [wider, taller].map(|by| (by / least).max(LEAST_SCALE)),
        )
    }

    pub fn apply(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [a, b, c, d] = self.matrix;
        [
            a * x + c * y + self.translate[0],
            b * x + d * y + self.translate[1],
        ]
    }

    /// Returns the bounding box of a transformed rectangle.
    pub fn bounds(&self, rect: Rect) -> Rect {
        if self.is_identity() {
            return rect;
        }
        around(corners(rect).map(|corner| self.apply(corner)))
    }

    /// Returns the bounding box of what maps into `rect`; `None` when the map is not invertible.
    pub fn bounds_before(&self, rect: Rect) -> Option<Rect> {
        if self.is_identity() {
            return Some(rect);
        }
        let mut before = corners(rect);
        for corner in &mut before {
            *corner = self.invert(*corner)?;
        }
        Some(around(before))
    }

    /// Returns the point that maps to `point`; `None` when the map is not invertible.
    pub fn invert(&self, point: [f32; 2]) -> Option<[f32; 2]> {
        let [a, b, c, d] = self.matrix;
        let determinant = a * d - b * c;
        if determinant.abs() <= f32::EPSILON {
            return None;
        }
        let [x, y] = [point[0] - self.translate[0], point[1] - self.translate[1]];
        Some([(d * x - c * y) / determinant, (a * y - b * x) / determinant])
    }

    /// Applies `self` first, and then `outer`.
    pub fn then(&self, outer: &Self) -> Self {
        let [a1, b1, c1, d1] = self.matrix;
        let [a2, b2, c2, d2] = outer.matrix;
        Self {
            matrix: [
                a2 * a1 + c2 * b1,
                b2 * a1 + d2 * b1,
                a2 * c1 + c2 * d1,
                b2 * c1 + d2 * d1,
            ],
            translate: outer.apply(self.translate),
        }
    }
}

fn corners(rect: Rect) -> [[f32; 2]; 4] {
    let (right, bottom) = (rect.x + rect.w, rect.y + rect.h);
    [
        [rect.x, rect.y],
        [right, rect.y],
        [rect.x, bottom],
        [right, bottom],
    ]
}

fn around(points: [[f32; 2]; 4]) -> Rect {
    let (mut low, mut high) = (points[0], points[0]);
    for [x, y] in points {
        low = [low[0].min(x), low[1].min(y)];
        high = [high[0].max(x), high[1].max(y)];
    }
    Rect::new(low[0], low[1], high[0] - low[0], high[1] - low[1])
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn each_axis_is_scaled_before_the_turn() {
        let both = Transform::around_axes([10.0, 10.0], [2.0, 0.5], FRAC_PI_2);
        assert!(close(both.apply([10.0, 10.0]), [10.0, 10.0]));
        assert!(close(both.apply([11.0, 10.0]), [10.0, 12.0]), "across");
        assert!(close(both.apply([10.0, 12.0]), [9.0, 10.0]), "down");
        assert!(close(both.scale_axes(), [2.0, 0.5]));
        assert_eq!(
            Transform::around([3.0, 4.0], 1.5, 0.3),
            Transform::around_axes([3.0, 4.0], [1.5, 1.5], 0.3)
        );
    }

    #[test]
    fn a_mirrored_box_has_a_width_and_a_flat_one_no_way_back() {
        let mirror = Transform::around_axes([10.0, 0.0], [-1.0, 1.0], 0.0);
        let bounds = mirror.bounds(Rect::new(0.0, 0.0, 5.0, 8.0));
        assert_eq!(bounds, Rect::new(15.0, 0.0, 5.0, 8.0));
        assert_eq!(mirror.invert([16.0, 3.0]), Some([4.0, 3.0]));
        assert_eq!(mirror.scale_axes(), [1.0, 1.0]);
        let flat = Transform::around_axes([10.0, 0.0], [0.0, 1.0], 0.0);
        assert_eq!(flat.invert([10.0, 3.0]), None);
    }

    #[test]
    fn a_flat_box_still_has_scales_to_divide_by() {
        for flat in [[0.0, 1.0], [1.0, 0.0], [0.0, 0.0]] {
            let (least, grown) = Transform::around_axes([3.0, 4.0], flat, 0.0).least_scale();
            let divided = [1.0 / least, 1.0 / grown[0], 1.0 / grown[1]];
            assert!(divided.iter().all(|by| by.is_finite()), "{flat:?}");
        }
    }

    #[test]
    fn scaling_around_a_pivot_keeps_the_pivot_in_place() {
        let grow = Transform::around([10.0, 10.0], 2.0, 0.0);
        assert!(close(grow.apply([10.0, 10.0]), [10.0, 10.0]));
        assert!(close(grow.apply([15.0, 10.0]), [20.0, 10.0]));
    }

    #[test]
    fn a_quarter_turn_takes_right_to_down() {
        let turn = Transform::around([0.0, 0.0], 1.0, FRAC_PI_2);
        assert!(
            close(turn.apply([1.0, 0.0]), [0.0, 1.0]),
            "{:?}",
            turn.apply([1.0, 0.0])
        );
    }

    #[test]
    fn what_maps_into_a_box_is_inside_the_bounds_before_it() {
        let map = Transform::around([3.0, 4.0], 2.0, 0.3);
        let shown = Rect::new(10.0, 20.0, 30.0, 40.0);
        let before = map.bounds_before(shown).expect("invertible");
        for corner in corners(shown) {
            let Some([x, y]) = map.invert(corner) else {
                panic!("invertible");
            };
            assert!(
                x >= before.x && x <= before.x + before.w,
                "{x} in {before:?}"
            );
            assert!(
                y >= before.y && y <= before.y + before.h,
                "{y} in {before:?}"
            );
        }
        let half = Transform::around([0.0, 0.0], 2.0, 0.0);
        assert_eq!(
            half.bounds_before(shown),
            Some(Rect::new(5.0, 10.0, 15.0, 20.0))
        );
        let flat = Transform::around([0.0, 0.0], 0.0, 0.0);
        assert_eq!(flat.bounds_before(shown), None);
    }

    #[test]
    fn inverting_returns_the_original_point() {
        let map = Transform::around([3.0, 4.0], 1.5, 0.3);
        let point = [7.0, -2.0];
        assert!(close(
            map.invert(map.apply(point)).expect("invertible"),
            point
        ));
        assert!(
            Transform::around([0.0, 0.0], 0.0, 0.0)
                .invert(point)
                .is_none()
        );
    }

    #[test]
    fn composing_applies_the_inner_map_first() {
        let inner = Transform::around([0.0, 0.0], 2.0, 0.0);
        let outer = Transform::around([5.0, 5.0], 1.0, FRAC_PI_2);
        let point = [3.0, 1.0];
        let composed = inner.then(&outer);
        assert!(close(
            composed.apply(point),
            outer.apply(inner.apply(point))
        ));
    }

    #[test]
    fn the_scale_of_a_turn_is_its_growth() {
        assert!((Transform::around([4.0, 9.0], 2.5, 1.1).scale() - 2.5).abs() < 1e-5);
        assert_eq!(Transform::IDENTITY.scale(), 1.0);
    }

    #[test]
    fn the_bounds_of_a_turned_square_hold_its_corners() {
        let turn = Transform::around([5.0, 5.0], 1.0, std::f32::consts::FRAC_PI_4);
        let bounds = turn.bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let half = 50.0_f32.sqrt();
        assert!((bounds.x - (5.0 - half)).abs() < 1e-4);
        assert!((bounds.w - 2.0 * half).abs() < 1e-4);
        let rect = Rect::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(Transform::IDENTITY.bounds(rect), rect);
    }
}
