//! The quick ways to paint a box, against the color of each of its pixels.

use aratu_scene::{Corners, Placement, Radii, Transform};

use super::*;
use crate::canvas::{Bitmap, Surface};

const WIDTH: u32 = 90;
const HEIGHT: u32 = 70;
const OPACITIES: [f32; 3] = [1.0, 1.0, 0.6];
const CORNERS: [Corners; 4] = [
    Corners::TOP_LEFT,
    Corners::BOTTOM_RIGHT,
    Corners::BOTTOM,
    Corners::RIGHT,
];

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn color(&mut self) -> Rgba {
        let [r, g, b] = [0; 3].map(|_| self.below(256) as u8);
        Rgba::new(r, g, b, self.pick(&[255, 255, 255, 120]))
    }

    // On whole pixels as often as not.
    fn side(&mut self, limit: u32) -> f32 {
        let part = self.pick(&[0.0, 0.0, 0.5, 0.31]);
        self.below(limit) as f32 + part
    }

    fn style(&mut self) -> QuadStyle {
        let (color, end) = (self.color(), self.color());
        let style = match self.below(5) {
            0 => QuadStyle::fill(color),
            1 | 2 => QuadStyle::fill(color).border(self.pick(&[1.0, 2.0, 2.6]), end),
            3 => QuadStyle::gradient(color, end, self.below(7) as f32),
            _ => QuadStyle::shadow(color, 1.0 + self.below(9) as f32),
        };
        let corners = self.pick(&[Corners::ALL, Corners::ALL, Corners::TOP, Corners::LEFT]);
        let radii = Radii::all(self.pick(&[0.0, 0.0, 3.0, 7.5, 40.0])).only(corners);
        style.with_radii(match self.below(3) {
            0 => radii.with(self.pick(&CORNERS), self.pick(&[0.0, 5.0, 16.5, 60.0])),
            _ => radii,
        })
    }

    fn mapping(&mut self) -> Mapping {
        let place = self.pick(&[0.0, 0.0, 0.31]);
        let turn = self.pick(&[0.0, 0.0, 0.05, 1.3]);
        let turned = Transform::around([45.0, 35.0], self.pick(&[1.0, 1.0, 0.8]), turn);
        placed(turned, [place, place], self.pick(&OPACITIES))
    }
}

fn placed(transform: Transform, offset: [f32; 2], opacity: f32) -> Mapping {
    let place = Placement {
        offset,
        transform,
        opacity,
        ..Placement::default()
    };
    Mapping::new(&place, 1.0, [0, 0])
}

#[test]
fn a_box_painted_the_quick_way_has_the_color_of_each_pixel() {
    let mut masks = ShadowMasks::default();
    for seed in 1..=3_000 {
        let mut random = Random(seed);
        let [x, y, w, h] = [40, 30, 80, 60].map(|limit| random.side(limit));
        let (rect, style) = (Rect::new(x, y, w, h), random.style());
        let mapping = random.mapping();
        let whole = Area::new([0, 0], [WIDTH, HEIGHT]);
        let clip = random
            .pick(&[&whole, &Area::new([13, 9], [50, 41])])
            .clone();
        let Some(look) = Look::new(rect, &style, mapping, None) else {
            continue;
        };
        let [mut quick, mut slow] = [(); 2].map(|()| Bitmap::new(WIDTH, HEIGHT));
        for bitmap in [&mut quick, &mut slow] {
            bitmap.pixels().fill(0xff80_c0e0);
        }
        look.paint(
            &mut Canvas::new(&mut quick),
            &clip,
            mapping,
            Area::EMPTY,
            &mut masks,
        );
        let canvas = &mut Canvas::new(&mut slow);
        each_turned_row(&look, &clip, mapping, |row| {
            look.paint_pixels(canvas, row, row.across.clone());
        });
        let channels = quick.as_bytes().iter().zip(slow.as_bytes());
        for (at, (quick, slow)) in channels.enumerate() {
            let (x, y) = (at / 4 % WIDTH as usize, at / 4 / WIDTH as usize);
            assert!(
                quick.abs_diff(*slow) <= 3,
                "seed {seed}, ({x}, {y}): {quick} for {slow}, {rect:?} {style:?} {mapping:?}"
            );
        }
    }
}

#[test]
fn only_the_edge_of_a_round_corner_is_worked_out_pixel_by_pixel() {
    let mapping = placed(Transform::IDENTITY, [0.0, 0.0], 1.0);
    let (rect, whole) = (
        Rect::new(0.0, 0.0, 400.0, 300.0),
        Area::new([0, 0], [400, 300]),
    );
    let line = Rgba::new(0, 0, 0, 255);
    for (style, most) in [
        (QuadStyle::fill(Rgba::WHITE), 5.0),
        (QuadStyle::gradient(Rgba::WHITE, line, 0.5), 5.0),
        (QuadStyle::fill(Rgba::WHITE).border(2.0, line), 10.0),
    ] {
        let look = Look::new(rect, &style.radius(100.0), mapping, None).expect("it paints");
        let place = Upright::new(&look, &whole, mapping, Area::EMPTY);
        let mut row = upright::RowColors::default();
        let mut worked_out = |y: i32| {
            look.work_out(&mut row, &place, y as f32 + 0.5 - 150.0);
            row.edges()
        };
        let edges: usize = (0..100).map(&mut worked_out).sum();
        assert!((edges as f32) < 100.0 * most, "{edges} pixels of {style:?}");
    }
}

#[test]
fn what_a_later_box_hides_is_left_as_it_was() {
    let mapping = placed(Transform::IDENTITY, [0.0, 0.0], 1.0);
    let (lower, upper) = (
        Rect::new(5.0, 5.0, 60.0, 50.0),
        Rect::new(10.3, 12.0, 30.0, 20.0),
    );
    let style = QuadStyle::fill(Rgba::BLACK);
    let hidden = pixels_hidden_by(upper, &style, mapping);
    assert_eq!(hidden, Area::new([11, 12], [29, 20]), "as large as it is");
    let look = Look::new(lower, &style.radius(4.0), mapping, None).expect("it paints");
    let mut bitmap = Bitmap::new(WIDTH, HEIGHT);
    let whole = Area::new([0, 0], [WIDTH, HEIGHT]);
    let masks = &mut ShadowMasks::default();
    look.paint(
        &mut Canvas::new(&mut bitmap),
        &whole,
        mapping,
        hidden,
        masks,
    );
    let is_painted = |x: usize, y: usize| bitmap.as_bytes()[(y * WIDTH as usize + x) * 4 + 3] > 0;
    assert!(!is_painted(25, 20), "in the middle of the upper one");
    assert!(is_painted(10, 20) && is_painted(40, 20), "under its edges");
    assert!(!is_painted(11, 20) && !is_painted(39, 20), "beside them");
    assert!(is_painted(50, 20) && is_painted(25, 40), "around it");

    let glass = QuadStyle::fill(Rgba::new(0, 0, 0, 200));
    assert_eq!(pixels_hidden_by(upper, &glass, mapping), Area::EMPTY);
    let faded = placed(Transform::IDENTITY, [0.0, 0.0], 0.5);
    assert_eq!(pixels_hidden_by(upper, &style, faded), Area::EMPTY);
}
