//! The corners of a box, in pixels about its center: top left, top right, bottom left and bottom
//! right. `shapes.wgsl` has the same.

#[derive(Clone, Copy)]
pub(crate) struct Arcs {
    pub(crate) half_size: [f32; 2],
    pub(crate) radii: [f32; 4],
    pub(crate) largest: f32,
    kind: Kind,
}

// Where one goes past the middle of a side, more than the nearest corner may cut a point.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Even,
    Uneven,
    PastTheMiddle,
}

fn cut_by(radius: f32, depth: f32) -> f32 {
    let into = (radius - depth).max(0.0);
    radius - (radius * radius - into * into).max(0.0).sqrt()
}

impl Arcs {
    pub(crate) fn new(half_size: [f32; 2], radii: [f32; 4]) -> Self {
        let largest = radii.into_iter().fold(0.0, f32::max);
        let shorter_side = half_size[0].min(half_size[1]);
        Self {
            half_size,
            radii,
            largest,
            kind: if radii == [largest; 4] {
                Kind::Even
            } else if largest > shorter_side {
                Kind::PastTheMiddle
            } else {
                Kind::Uneven
            },
        }
    }

    fn radius_near(&self, [x, y]: [f32; 2]) -> f32 {
        self.radii[usize::from(x >= 0.0) + 2 * usize::from(y >= 0.0)]
    }

    pub(crate) fn is_square_near(&self, at: [f32; 2]) -> bool {
        match self.kind {
            Kind::Even => self.largest == 0.0,
            Kind::Uneven => self.radius_near(at) == 0.0,
            Kind::PastTheMiddle => false,
        }
    }

    pub(crate) fn distance_past(&self, [x, y]: [f32; 2]) -> f32 {
        #[cfg(test)]
        crate::counted::add_one();
        let nearest = [-x.abs(), -y.abs()];
        match self.kind {
            Kind::Even => self.past_top_left(nearest, self.largest),
            Kind::Uneven => self.past_top_left(nearest, self.radius_near([x, y])),
            Kind::PastTheMiddle => {
                let points = [[x, y], [-x, y], [x, -y], [-x, -y]];
                let past = points.iter().zip(self.radii);
                let past = past.map(|(at, radius)| self.past_top_left(*at, radius));
                past.fold(f32::MIN, f32::max)
            }
        }
    }

    fn past_top_left(&self, [x, y]: [f32; 2], radius: f32) -> f32 {
        let [wide, tall] = self.half_size;
        let past = [radius - wide - x, radius - tall - y];
        let around_corner = past[0].max(0.0).hypot(past[1].max(0.0));
        around_corner + past[0].max(past[1]).min(0.0) - radius
    }

    pub(crate) fn is_even(&self) -> bool {
        self.kind == Kind::Even
    }

    // How far from the middle a row is `inside` of the sides and of the corners at least, if it is
    // so far from the top and the bottom.
    pub(crate) fn half_width_inside(&self, row: f32, inside: f32) -> f32 {
        let [wide, tall] = self.half_size;
        let (arc, past) = (self.largest - inside, row.abs() - (tall - self.largest));
        if past <= 0.0 {
            return wide - inside;
        }
        let along = (arc.max(0.0).powi(2) - past * past).max(0.0).sqrt();
        wide - self.largest + along
    }

    pub(crate) fn cut_from_left_and_right_at(&self, row: f32) -> [f32; 2] {
        let [_, tall] = self.half_size;
        if self.is_even() {
            return [cut_by(self.largest, tall - row.abs()); 2];
        }
        let [top_left, top_right, bottom_left, bottom_right] = self.radii;
        [(top_left, bottom_left), (top_right, bottom_right)]
            .map(|(top, bottom)| cut_by(top, tall + row).max(cut_by(bottom, tall - row)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_corner_cuts_with_its_own_radius() {
        let arcs = Arcs::new([50.0, 40.0], [10.0, 20.0, 0.5, 40.0]);
        let corners = [[-50.0, -40.0], [50.0, -40.0], [-50.0, 40.0], [50.0, 40.0]];
        for (at, radius) in corners.into_iter().zip(arcs.radii) {
            let expected = radius * (std::f32::consts::SQRT_2 - 1.0);
            assert!((arcs.distance_past(at) - expected).abs() < 1e-4, "{at:?}");
        }
        assert_eq!(arcs.distance_past([0.0, -40.0]), 0.0);
        assert_eq!(arcs.distance_past([0.0, 0.0]), -40.0);
    }

    #[test]
    fn a_long_arc_cuts_past_the_middle_of_its_sides() {
        let leaf = Arcs::new([50.0, 50.0], [100.0, 0.0, 0.0, 100.0]);
        let from_corner = |x: f32, y: f32| x.hypot(y) - 100.0;
        assert_eq!(leaf.distance_past([-30.0, 20.0]), from_corner(80.0, 30.0));
        assert_eq!(leaf.distance_past([20.0, -30.0]), from_corner(30.0, 80.0));
        let [left, right] = leaf.cut_from_left_and_right_at(-49.0);
        assert!(left > 85.0 && right < 0.01, "{left} {right}");
    }
}
