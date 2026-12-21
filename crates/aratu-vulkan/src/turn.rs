/// How far a frame is drawn turned, clockwise, so that the display has nothing to turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl Turn {
    /// The width and height of the frame, for the ones it has upright.
    pub fn size(self, [width, height]: [u32; 2]) -> [u32; 2] {
        match self {
            Self::None | Self::Half => [width, height],
            Self::Quarter | Self::ThreeQuarters => [height, width],
        }
    }

    /// Turns a vector whose second axis points down.
    pub(crate) fn vector(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self {
            Self::None => [x, y],
            Self::Quarter => [-y, x],
            Self::Half => [-x, -y],
            Self::ThreeQuarters => [y, -x],
        }
    }

    /// Where a rectangle of an upright frame of this size, `[x, y, width, height]`, goes.
    pub fn rect(self, [x, y, w, h]: [u32; 4], [width, height]: [u32; 2]) -> [u32; 4] {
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

    const TURNS: [Turn; 4] = [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarters];

    #[test]
    fn a_quarter_turn_takes_the_top_to_the_right() {
        assert_eq!(Turn::Quarter.vector([0.0, -1.0]), [1.0, 0.0]);
        assert_eq!(Turn::Half.vector([0.0, -1.0]), [0.0, 1.0]);
        assert_eq!(Turn::ThreeQuarters.vector([0.0, -1.0]), [-1.0, 0.0]);
    }

    #[test]
    fn rectangles_turn_the_way_vectors_do() {
        let upright = [30, 50];
        let clip = |point: [u32; 2], [width, height]: [u32; 2]| {
            let side = |at: u32, length: u32| 2.0 * at as f32 / length as f32 - 1.0;
            [side(point[0], width), side(point[1], height)]
        };
        for turn in TURNS {
            let [x, y, w, h] = turn.rect([4, 6, 10, 20], upright);
            let size = turn.size(upright);
            let turned = turn.vector(clip([4 + 5, 6 + 10], upright));
            let center = clip([x + w / 2, y + h / 2], size);
            for (a, b) in turned.into_iter().zip(center) {
                assert!((a - b).abs() < 1e-6, "{turn:?}: {turned:?} and {center:?}");
            }
            assert!(x + w <= size[0] && y + h <= size[1], "{turn:?}");
        }
    }
}
