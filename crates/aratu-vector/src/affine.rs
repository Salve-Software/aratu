use crate::Point;

/// An affine map: `(a x + c y + e, b x + d y + f)` for `[a, b, c, d, e, f]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f32; 6]);

impl Default for Affine {
    fn default() -> Self {
        Self::scale(1.0)
    }
}

impl Affine {
    pub const fn scale(by: f32) -> Self {
        Self([by, 0.0, 0.0, by, 0.0, 0.0])
    }

    pub const fn translate([x, y]: Point) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn apply(&self, [x, y]: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// Applies `inner` first, and then `self`.
    pub fn after(&self, inner: &Self) -> Self {
        let [a, b, c, d, ..] = self.0;
        let [ia, ib, ic, id, x, y] = inner.0;
        let [x, y] = self.apply([x, y]);
        Self([
            a * ia + c * ib,
            b * ia + d * ib,
            a * ic + c * id,
            b * ic + d * id,
            x,
            y,
        ])
    }

    pub fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let determinant = a * d - b * c;
        if determinant.abs() <= f32::EPSILON {
            return None;
        }
        let [ia, ib, ic, id] = [d, -b, -c, a].map(|value| value / determinant);
        Some(Self([
            ia,
            ib,
            ic,
            id,
            -(ia * e + ic * f),
            -(ib * e + id * f),
        ]))
    }

    /// Returns how much longer each axis gets.
    pub fn stretch(&self) -> Point {
        let [a, b, c, d, ..] = self.0;
        [a.hypot(b), c.hypot(d)]
    }

    /// Maps a distance, which has no place.
    pub fn apply_to_way(&self, [x, y]: Point) -> Point {
        let [a, b, c, d, ..] = self.0;
        [a * x + c * y, b * x + d * y]
    }

    /// Returns the mean scale factor.
    pub fn growth(&self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_undoes_its_inverse() {
        let map = Affine([2.0, 0.5, -1.0, 3.0, 7.0, -4.0]);
        let back = map.inverse().expect("it does not flatten");
        let [x, y] = back.apply(map.apply([5.0, -2.0]));
        assert!((x - 5.0).abs() < 1e-4 && (y + 2.0).abs() < 1e-4, "{x}, {y}");
        assert!(Affine([1.0, 2.0, 2.0, 4.0, 0.0, 0.0]).inverse().is_none());
    }

    #[test]
    fn the_inner_map_goes_first() {
        let both = Affine::scale(2.0).after(&Affine::translate([3.0, 1.0]));
        assert_eq!(both.apply([1.0, 1.0]), [8.0, 4.0]);
        assert_eq!(both.growth(), 2.0);
    }
}
