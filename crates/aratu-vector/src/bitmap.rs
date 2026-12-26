//! Pixels among the shapes of a drawing.

use std::sync::Arc;

use crate::bounds::Bounds;
use crate::{Affine, Paint, Point};

/// Pixels in a drawing, such as those of letters or of a photo, as large as they are at any scale.
/// Their corner goes to the pixel nearest to `at`, and `text` is what they say.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub at: Point,
    pub size: [u32; 2],
    pub texels: Texels,
    pub text: Option<Arc<str>>,
}

/// The rows of a bitmap, from the top: how much of each pixel a paint covers, one byte for each, or
/// their colors in premultiplied RGBA.
#[derive(Clone, Debug, PartialEq)]
pub enum Texels {
    Coverage {
        levels: Arc<Vec<u8>>,
        paint: Paint,
        opacity: f32,
    },
    Colors(Arc<Vec<u8>>),
}

impl Bitmap {
    pub(crate) fn bounds(&self, map: &Affine) -> Option<Bounds> {
        let low = map.apply(self.at).map(f32::round);
        let high = [0, 1].map(|side| low[side] + self.size[side] as f32);
        self.size
            .iter()
            .all(|side| *side > 0)
            .then_some([low, high])
    }

    pub(crate) fn rows_in<'a>(
        &self,
        texels: &'a [u8],
        channels: usize,
        ([corner, _], [low, high]): (Bounds, Bounds),
    ) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        let [left, top] = [0, 1].map(|side| (low[side] - corner[side]) as usize);
        let [width, height] = [0, 1].map(|side| (high[side] - low[side]) as usize);
        let rows = texels.chunks_exact(self.size[0] as usize * channels);
        let rows = rows.skip(top).take(height);
        rows.map(move |row| &row[left * channels..][..width * channels])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ColorStops, Drawing, Gradient, Group, Item, Painted, PathCommand, Rasterizer, Shader,
        Shape, Spread, Stencil, StencilKind,
    };

    const GREEN: Paint = Paint::Color([0, 200, 0]);

    fn letters(at: Point, size: [u32; 2], paint: Paint, opacity: f32) -> Item {
        let count = (size[0] * size[1]) as usize;
        let levels = (0..count).map(|at| if at % 2 == 0 { 255 } else { 0 });
        Item::Bitmap(Bitmap {
            at,
            size,
            texels: Texels::Coverage {
                levels: Arc::new(levels.collect()),
                paint,
                opacity,
            },
            text: None,
        })
    }

    fn photo(at: Point, size: [u32; 2], texel: impl Fn(u32, u32) -> [u8; 4]) -> Item {
        let texel = &texel;
        let texels = (0..size[1]).flat_map(|y| (0..size[0]).flat_map(move |x| texel(x, y)));
        Item::Bitmap(Bitmap {
            at,
            size,
            texels: Texels::Colors(Arc::new(texels.collect())),
            text: None,
        })
    }

    fn triangle() -> Item {
        Item::Shape(Shape {
            steps: vec![
                PathCommand::Move([0.0, 0.0]),
                PathCommand::Line([4.0, 0.0]),
                PathCommand::Line([0.0, 4.0]),
            ],
            map: Affine::default(),
            stroke: None,
            even_odd: false,
            paint: Paint::Ink,
            opacity: 1.0,
        })
    }

    fn drawing(items: Vec<Item>) -> Drawing {
        Drawing {
            size: [4.0, 4.0],
            items,
            ..Drawing::default()
        }
    }

    fn painted(items: Vec<Item>) -> Vec<[u8; 4]> {
        texels_of(&drawing(items))
    }

    fn texels_of(drawing: &Drawing) -> Vec<[u8; 4]> {
        drawing.paint([8, 8]).as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn letters_cover_whole_pixels_with_their_paint() {
        let texels = painted(vec![letters([1.1, 0.5], [3, 2], GREEN, 1.0)]);
        let row = |y: usize| [1, 2, 3, 4, 5].map(|x| texels[y * 8 + x][1]);
        assert_eq!(row(0), [0; 5]);
        assert_eq!(row(1), [0, 200, 0, 200, 0], "at the nearest pixel");
        assert_eq!(row(2), [0, 0, 200, 0, 0]);
        assert_eq!(row(3), [0; 5], "no larger at another scale");
        let faint = painted(vec![letters([0.0, 0.0], [1, 1], GREEN, 0.5)]);
        assert_eq!(faint[0], [0, 100, 0, 128]);
    }

    #[test]
    fn letters_take_the_colors_of_a_gradient_where_they_are() {
        let stops = vec![(0.0, [1.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 0.0, 1.0, 1.0])];
        let line = ColorStops {
            stops,
            spread: Spread::Pad,
        };
        for (of_box, end) in [(false, 4.0), (true, 1.0)] {
            let shader = Shader::linear([0.0; 2], [end, 0.0], line.clone());
            let gradient = Gradient {
                shader: shader.expect("two points"),
                map: Affine::default(),
                of_box,
            };
            let texels = texels_of(&Drawing {
                gradients: vec![gradient],
                ..drawing(vec![letters([0.0; 2], [8, 1], Paint::Gradient(0), 1.0)])
            });
            assert_eq!(texels[0][3], 255);
            assert!(texels[0][0] > 230 && texels[6][2] > 200, "{texels:?}");
        }
    }

    #[test]
    fn a_photo_shows_what_is_under_its_clear_parts() {
        let under = photo([0.0; 2], [8, 8], |_, _| [200, 0, 0, 255]);
        let over = photo([1.0, 1.0], [2, 1], |x, _| {
            [0, 0, 128 * x as u8, 128 * x as u8]
        });
        let texels = painted(vec![under, over]);
        assert_eq!(texels[2 * 8 + 2], [200, 0, 0, 255]);
        assert_eq!(texels[2 * 8 + 3], [100, 0, 128, 255]);
        let too_bright = photo([0.0; 2], [1, 1], |_, _| [250, 250, 250, 10]);
        let white = photo([0.0; 2], [1, 1], |_, _| [255; 4]);
        assert_eq!(painted(vec![white, too_bright])[0], [255; 4]);
    }

    #[test]
    fn what_is_past_the_view_is_cut() {
        let photo = photo([-1.0, 3.0], [4, 9], |x, y| [x as u8, y as u8, 0, 255]);
        let texels = painted(vec![photo, letters([3.5, -9.0], [40, 40], GREEN, 1.0)]);
        assert_eq!(
            texels[6 * 8..][..3],
            [[2, 0, 0, 255], [3, 0, 0, 255], [0; 4]]
        );
        assert_eq!(texels[7 * 8][1], 1);
        assert_eq!(texels[7][1] | texels[8 + 7][1], 200);
        assert_eq!(
            painted(vec![letters([50.0; 2], [2, 2], GREEN, 1.0)]),
            [[0; 4]; 64]
        );
        assert_eq!(
            painted(vec![letters([0.0; 2], [0, 9], GREEN, 1.0)]),
            [[0; 4]; 64]
        );
    }

    #[test]
    fn a_group_cuts_and_fades_its_bitmaps() {
        let whole = photo([0.0; 2], [8, 8], |_, _| [0, 0, 200, 255]);
        let of = |items: Vec<Item>, inside: Item| {
            let stencil = Stencil {
                items: vec![inside],
                kind: StencilKind::Alpha,
            };
            let group = Group {
                items,
                area: None,
                stencils: vec![stencil],
                opacity: 0.5,
            };
            painted(vec![Item::Group(group)])
        };
        let in_a_path = of(vec![whole.clone()], triangle());
        assert_eq!((in_a_path[0], in_a_path[63]), ([0, 0, 100, 128], [0; 4]));
        let in_letters = of(vec![whole], letters([0.0; 2], [2, 1], GREEN, 1.0));
        assert_eq!(in_letters[..3], [[0, 0, 100, 128], [0; 4], [0; 4]]);
    }

    #[test]
    fn a_drawing_tells_what_is_written_in_it() {
        let says = |text: &str| match letters([0.0; 2], [1, 1], GREEN, 1.0) {
            Item::Bitmap(bitmap) => Item::Bitmap(Bitmap {
                text: Some(text.into()),
                ..bitmap
            }),
            other => other,
        };
        let group = |opacity: f32, items: Vec<Item>| {
            Item::Group(Group {
                items,
                area: None,
                stencils: Vec::new(),
                opacity,
            })
        };
        let dot = photo([0.0; 2], [1, 1], |_, _| [255; 4]);
        let items = vec![
            says("0h"),
            triangle(),
            group(0.5, vec![says("6h"), dot]),
            group(0.0, vec![says("hidden")]),
            says("12h"),
        ];
        assert_eq!(drawing(items).texts(), ["0h", "6h", "12h"]);
    }

    #[test]
    fn only_other_pixels_are_painted_again() {
        let mut rasterizer = Rasterizer::default();
        let [label, mark] = [
            letters([0.0; 2], [8, 2], GREEN, 1.0),
            letters([0.0, 2.0], [3, 2], GREEN, 1.0),
        ];
        let before = drawing(vec![label.clone(), mark]);
        let same = drawing(vec![label.clone(), letters([0.0, 2.0], [3, 2], GREEN, 1.0)]);
        let moved = drawing(vec![label, letters([1.0, 2.0], [3, 2], GREEN, 1.0)]);
        let mut changed_to = |now: &Drawing| {
            let painted = Painted::new(&before, 2.0, &mut rasterizer).expect("letters");
            let painted = painted.update(&before, now, &mut rasterizer);
            painted.expect("letters").changed().collect::<Vec<_>>()
        };
        assert!(changed_to(&same).is_empty(), "the same in other memory");
        assert_eq!(changed_to(&moved), [[[0, 4], [5, 2]]]);
    }
}
