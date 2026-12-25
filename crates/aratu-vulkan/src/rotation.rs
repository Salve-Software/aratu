/// The clockwise rotation a frame is drawn with, so that the display has nothing to rotate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl Rotation {
    /// Returns the size of the rotated frame.
    pub fn rotate_size(self, [width, height]: [u32; 2]) -> [u32; 2] {
        match self {
            Self::None | Self::Half => [width, height],
            Self::Quarter | Self::ThreeQuarters => [height, width],
        }
    }

    pub(crate) fn rotate_vector(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self {
            Self::None => [x, y],
            Self::Quarter => [-y, x],
            Self::Half => [-x, -y],
            Self::ThreeQuarters => [y, -x],
        }
    }

    pub(crate) fn rotate_point(self, [x, y]: [f32; 2], size: [u32; 2]) -> [f32; 2] {
        let [width, height] = size.map(|side| side as f32);
        match self {
            Self::None => [x, y],
            Self::Quarter => [height - y, x],
            Self::Half => [width - x, height - y],
            Self::ThreeQuarters => [y, width - x],
        }
    }

    /// Rotates the rectangle `[x, y, width, height]` of an upright frame of this size.
    pub fn rotate_rect(self, [x, y, w, h]: [u32; 4], [width, height]: [u32; 2]) -> [u32; 4] {
        match self {
            Self::None => [x, y, w, h],
            Self::Quarter => [height - y - h, x, h, w],
            Self::Half => [width - x - w, height - y - h, w, h],
            Self::ThreeQuarters => [y, width - x - w, h, w],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: [Rotation; 4] = [
        Rotation::None,
        Rotation::Quarter,
        Rotation::Half,
        Rotation::ThreeQuarters,
    ];

    #[test]
    fn a_quarter_turn_takes_the_top_to_the_right() {
        assert_eq!(Rotation::Quarter.rotate_vector([0.0, -1.0]), [1.0, 0.0]);
        assert_eq!(Rotation::Half.rotate_vector([0.0, -1.0]), [0.0, 1.0]);
        assert_eq!(
            Rotation::ThreeQuarters.rotate_vector([0.0, -1.0]),
            [-1.0, 0.0]
        );
    }

    #[test]
    fn rectangles_turn_the_way_vectors_do() {
        let upright = [30, 50];
        let clip = |point: [u32; 2], [width, height]: [u32; 2]| {
            let side = |at: u32, length: u32| 2.0 * at as f32 / length as f32 - 1.0;
            [side(point[0], width), side(point[1], height)]
        };
        for turn in TURNS {
            let [x, y, w, h] = turn.rotate_rect([4, 6, 10, 20], upright);
            let size = turn.rotate_size(upright);
            let turned = turn.rotate_vector(clip([4 + 5, 6 + 10], upright));
            let center = clip([x + w / 2, y + h / 2], size);
            for (a, b) in turned.into_iter().zip(center) {
                assert!((a - b).abs() < 1e-6, "{turn:?}: {turned:?} and {center:?}");
            }
            assert!(x + w <= size[0] && y + h <= size[1], "{turn:?}");
            let center = [x + w / 2, y + h / 2].map(|at| at as f32);
            assert_eq!(turn.rotate_point([9.0, 16.0], upright), center);
        }
    }
}
