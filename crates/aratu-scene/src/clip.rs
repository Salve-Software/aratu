use crate::{Corners, Radii, Rect};

const SUBUNITS: f32 = 64.0;
const WHOLE: f32 = 255.0;

const CORNERS: [Corners; 4] = [
    Corners::TOP_LEFT,
    Corners::TOP_RIGHT,
    Corners::BOTTOM_LEFT,
    Corners::BOTTOM_RIGHT,
];

// The arc of a corner. It may start outside of the box, `past` each of its sides, in parts of the
// radius, where another box cut that one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bend {
    radius: u16,
    past: [u8; 2],
}

/// The part of the view where a layer is seen: a box, with corners that may be round.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clip {
    pub rect: Rect,
    bends: [Bend; 4],
}

/// A round corner of a clip. Of the points past `center` on the way to it, those farther than
/// `radius` are cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundCorner {
    pub corner: Corners,
    pub center: [f32; 2],
    pub radius: f32,
}

impl Bend {
    const NONE: Self = Self {
        radius: 0,
        past: [0, 0],
    };

    fn radius(self) -> f32 {
        f32::from(self.radius) / SUBUNITS
    }

    fn moved(self, by: [f32; 2]) -> Self {
        let radius = self.radius();
        if self == Self::NONE || by == [0.0, 0.0] {
            return self;
        }
        let past = [0, 1].map(|axis| f32::from(self.past[axis]) / WHOLE + by[axis] / radius);
        if past.iter().any(|past| *past >= 1.0) {
            return Self::NONE;
        }
        Self {
            past: past.map(|past| (past * WHOLE).round() as u8),
            ..self
        }
    }

    fn depth(self) -> f32 {
        self.radius() * (WHOLE - f32::from(self.past[0].max(self.past[1])))
    }

    fn between(self, next: Self, part: f32) -> Self {
        if self == Self::NONE || next == Self::NONE {
            return if self == Self::NONE { next } else { self };
        }
        let mix = |from: f32, to: f32| (from + (to - from) * part).round();
        let past = [0, 1].map(|axis| mix(self.past[axis].into(), next.past[axis].into()) as u8);
        Self {
            radius: mix(self.radius.into(), next.radius.into()) as u16,
            past,
        }
    }
}

fn is_right(corner: usize) -> bool {
    corner % 2 == 1
}

fn is_bottom(corner: usize) -> bool {
    corner >= 2
}

impl From<Rect> for Clip {
    fn from(rect: Rect) -> Self {
        Self {
            rect,
            bends: [Bend::NONE; 4],
        }
    }
}

impl Clip {
    /// Rounds the corners of a box as those of a quad with these radii are.
    pub fn rounded(rect: Rect, radii: Radii) -> Self {
        let bend = |radius: f32| Bend {
            radius: (radius * SUBUNITS).round() as u16,
            past: [0, 0],
        };
        Self {
            rect,
            bends: radii.within([rect.w, rect.h]).map(bend),
        }
    }

    pub fn is_round(&self) -> bool {
        let radii = self.bends.iter().fold(0, |all, bend| all | bend.radius);
        radii != 0
    }

    /// Returns which corners are round, in sight at least in part.
    pub fn corners(&self) -> Corners {
        let round = self.round_corners().map(|round| round.corner);
        round.fold(Corners::NONE, |all, corner| all | corner)
    }

    pub fn is_empty(&self) -> bool {
        self.rect.w <= 0.0 || self.rect.h <= 0.0
    }

    /// Returns the part that is in another too, which may be empty. A corner is that of the box that
    /// cuts more there.
    pub fn within(&self, other: &Self) -> Self {
        let (a, b) = (self.rect, other.rect);
        let (left, top) = (a.x.max(b.x), a.y.max(b.y));
        let right = (a.x + a.w).min(b.x + b.w);
        let bottom = (a.y + a.h).min(b.y + b.h);
        let rect = Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0));
        if !(self.is_round() || other.is_round()) || rect.w <= 0.0 || rect.h <= 0.0 {
            return Self::from(rect);
        }
        Self {
            rect,
            bends: std::array::from_fn(|corner| {
                let [own, of_other] = [self, other].map(|clip| clip.bend_in(corner, rect));
                if own.depth() >= of_other.depth() {
                    own
                } else {
                    of_other
                }
            }),
        }
    }

    fn bend_in(&self, corner: usize, part: Rect) -> Bend {
        let Rect { x, y, w, h } = self.rect;
        let across = if is_right(corner) {
            x + w - part.x - part.w
        } else {
            part.x - x
        };
        let down = if is_bottom(corner) {
            y + h - part.y - part.h
        } else {
            part.y - y
        };
        self.bends[corner].moved([across, down])
    }

    /// Returns the arcs of those corners.
    pub fn round_corners(&self) -> impl Iterator<Item = RoundCorner> + '_ {
        let bends = self.bends.iter().enumerate();
        bends.filter_map(|(corner, bend)| {
            let radius = bend.radius();
            let [across, down] = bend
                .past
                .map(|past| radius * (1.0 - f32::from(past) / WHOLE));
            let Rect { x, y, w, h } = self.rect;
            let center = [
                if is_right(corner) {
                    x + w - across
                } else {
                    x + across
                },
                if is_bottom(corner) {
                    y + h - down
                } else {
                    y + down
                },
            ];
            (radius > 0.0).then_some(RoundCorner {
                corner: CORNERS[corner],
                center,
                radius,
            })
        })
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.rect.contains(x, y) && !self.round_corners().any(|corner| corner.cuts([x, y]))
    }

    /// Returns it over another box, with corners as much larger as `growth` says.
    pub fn over(&self, rect: Rect, growth: f32) -> Self {
        let grown = |bend: Bend| Bend {
            radius: (f32::from(bend.radius) * growth).round() as u16,
            ..bend
        };
        Self {
            rect,
            bends: self.bends.map(grown),
        }
    }

    /// Returns it in pixels, with each side between two of them.
    pub fn in_pixels(&self, scale: f32) -> Self {
        let edge = |side: f32| (side * scale).round();
        let Rect { x, y, w, h } = self.rect;
        let (left, top) = (edge(x), edge(y));
        let rect = Rect::new(left, top, edge(x + w) - left, edge(y + h) - top);
        self.over(rect, scale)
    }

    pub(crate) fn between(&self, next: &Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        let (from, to) = (self.rect, next.rect);
        Self {
            rect: Rect::new(
                mix(from.x, to.x),
                mix(from.y, to.y),
                mix(from.w, to.w),
                mix(from.h, to.h),
            ),
            bends: std::array::from_fn(|corner| {
                self.bends[corner].between(next.bends[corner], part)
            }),
        }
    }
}

impl RoundCorner {
    /// Returns how far a point is past the arc, which is less than zero when it is not cut.
    pub fn past(&self, [x, y]: [f32; 2]) -> f32 {
        let toward = |from: f32, to: f32, is_after: bool| {
            let away = if is_after { to - from } else { from - to };
            away.max(0.0)
        };
        let across = toward(self.center[0], x, Corners::RIGHT.contains(self.corner));
        let down = toward(self.center[1], y, Corners::BOTTOM.contains(self.corner));
        across.hypot(down) - self.radius
    }

    /// Returns how far across from the center the points at a height are at most `past` the arc, or
    /// `None` if all of them are farther.
    pub fn reach_at(&self, y: f32, past: f32) -> Option<f32> {
        let is_after = Corners::BOTTOM.contains(self.corner);
        let down = if is_after {
            y - self.center[1]
        } else {
            self.center[1] - y
        };
        let (down, arc) = (down.max(0.0), self.radius + past);
        (down <= arc).then(|| (arc * arc - down * down).sqrt())
    }

    fn cuts(&self, point: [f32; 2]) -> bool {
        self.past(point) > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Rect = Rect::new(10.0, 20.0, 100.0, 60.0);

    fn corners(clip: &Clip) -> Vec<(Corners, [f32; 2], f32)> {
        let all = clip.round_corners();
        all.map(|it| (it.corner, it.center, it.radius)).collect()
    }

    #[test]
    fn a_row_reaches_as_far_as_its_points_are_past_the_arc() {
        let clip = Clip::rounded(BOX, Radii::all(8.0).only(Corners::BOTTOM_LEFT));
        let corner = clip.round_corners().next().expect("a corner");
        for (y, past) in [(70.0, 0.5), (74.5, -0.5), (79.0, 0.5), (77.0, 0.0)] {
            let across = corner.reach_at(y, past).expect("some of the row");
            let point = [corner.center[0] - across, y];
            assert!((corner.past(point) - past).abs() < 1e-4, "{y} {past}");
        }
        assert_eq!(corner.reach_at(79.9, -0.5), None);
    }

    #[test]
    fn a_box_with_a_radius_is_cut_at_its_corners() {
        let clip = Clip::rounded(BOX, Radii::all(8.0));
        assert!(clip.contains(10.0, 40.0) && clip.contains(18.0, 28.0));
        assert!(!clip.contains(11.0, 21.0) && !clip.contains(109.5, 79.5));
        assert!(!clip.contains(9.0, 40.0));
        let top = Clip::rounded(BOX, Radii::all(8.0).only(Corners::TOP));
        assert!(!top.contains(11.0, 21.0) && top.contains(109.5, 79.5));
        let pill = Clip::rounded(BOX, Radii::all(500.0).only(Corners::RIGHT));
        assert_eq!(corners(&pill)[0], (Corners::TOP_RIGHT, [80.0, 50.0], 30.0));
        assert!(!Clip::rounded(BOX, Radii::all(0.0)).is_round());
    }

    #[test]
    fn a_corner_that_goes_out_of_sight_is_cut_where_it_was() {
        let card = Clip::rounded(BOX, Radii::all(8.0));
        let view = Clip::from(Rect::new(0.0, 0.0, 200.0, 76.0));
        let seen = card.within(&view);
        assert_eq!(seen.rect, Rect::new(10.0, 20.0, 100.0, 56.0));
        let [.., left, right] = corners(&seen)[..] else {
            panic!("four corners, some in part")
        };
        for (corner, center, x) in [(left, left.1, 18.0), (right, right.1, 102.0)] {
            assert_eq!(corner.2, 8.0);
            assert_eq!(center[0], x);
            assert!((center[1] - 72.0).abs() < 0.02, "{center:?}");
        }
        assert!(!seen.contains(10.5, 75.9) && seen.contains(11.5, 75.9));
        let higher = Clip::from(Rect::new(0.0, 0.0, 200.0, 72.0));
        assert_eq!(corners(&card.within(&higher)).len(), 2, "the top ones");
        assert_eq!(card.within(&card), card);
    }

    #[test]
    fn each_corner_is_of_the_box_that_cuts_more_there() {
        let sheet = Clip::rounded(
            Rect::new(0.0, 0.0, 100.0, 400.0),
            Radii::all(16.0).only(Corners::TOP),
        );
        let card = Clip::rounded(Rect::new(0.0, -30.0, 100.0, 80.0), Radii::all(6.0));
        let seen = card.within(&sheet);
        assert_eq!(seen.rect, Rect::new(0.0, 0.0, 100.0, 50.0));
        let radii: Vec<_> = corners(&seen)
            .iter()
            .map(|(_, _, radius)| *radius)
            .collect();
        assert_eq!(radii, [16.0, 16.0, 6.0, 6.0]);
        let apart = Clip::from(Rect::new(300.0, 0.0, 10.0, 10.0));
        assert!(card.within(&apart).is_empty());
        assert!(!card.within(&apart).is_round());
    }

    #[test]
    fn it_takes_little_room() {
        assert_eq!(size_of::<Clip>(), 32);
    }
}
