//! Pictures painted a row at a time, against the color of each of their pixels.

use aratu_scene::{Corners, Placement, Radii, Transform};

use super::*;
use crate::canvas::{Bitmap, Surface};
use crate::counted::pixels_worked_out;

const WIDTH: u32 = 90;
const HEIGHT: u32 = 70;
const GROUND: u32 = 0xff80_c0e0;

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn texels(&mut self, [width, height]: [u32; 2]) -> Vec<u8> {
        let mut texel = || {
            let alpha = self.pick(&[255, 255, 130, 0]);
            let mut channel = || self.below(alpha + 1) as u8;
            [channel(), channel(), channel(), alpha as u8]
        };
        (0..width * height).flat_map(|_| texel()).collect()
    }

    fn style(&mut self, [width, height]: [u32; 2]) -> ImageStyle {
        let [left, top] = [width, height].map(|side| self.below(side));
        let [right, bottom] = [width - left, height - top].map(|side| 1 + self.below(side));
        let part = [left, top, right, bottom].map(|side| side as u16);
        let whole = [0, 0, width as u16, height as u16];
        let style = ImageStyle::new(0, self.pick(&[whole, part]));
        let corners = self.pick(&[Corners::ALL, Corners::TOP, Corners::LEFT]);
        let radii = Radii::all(self.pick(&[0.0, 0.0, 3.0, 7.5, 40.0])).only(corners);
        let other = self.pick(&[0.0, 5.0, 60.0]);
        let style = style.with_radii(match self.below(3) {
            0 => radii.with(Corners::BOTTOM_RIGHT, other),
            _ => radii,
        });
        self.pick(&[style, style.keeps_proportions()])
    }

    fn mapping(&mut self) -> Mapping {
        let place = Placement {
            offset: [self.pick(&[0.0, 0.31]); 2],
            transform: Transform::around([45.0, 35.0], self.pick(&[1.0, 1.0, 0.8, 1.7]), 0.0),
            opacity: self.pick(&[1.0, 1.0, 0.6]),
            stretch: self.pick(&[[0.0; 2], [0.0; 2], [6.0, -3.5]]),
            ..Placement::default()
        };
        Mapping::new(&place, 1.0, [0, 0])
    }
}

fn paint(paint: impl FnOnce(&mut Canvas<'_>)) -> Bitmap {
    let mut bitmap = Bitmap::new(WIDTH, HEIGHT);
    bitmap.pixels().fill(GROUND);
    paint(&mut Canvas::new(&mut bitmap));
    bitmap
}

#[test]
fn a_picture_painted_by_rows_has_the_color_of_each_pixel() {
    for seed in 1..=2_000 {
        let mut random = Random(seed);
        let size = [40, 30].map(|limit| 1 + random.below(limit));
        let (rgba, style, mapping) = (random.texels(size), random.style(size), random.mapping());
        let shown = [size.map(|side| side as f32), [31.0, 17.4], [70.0, 60.0]];
        let ([x, y], [w, h]) = ([12.0, 9.0], random.pick(&shown));
        let clips = [([0, 0], [WIDTH, HEIGHT]), ([13, 9], [50, 41])];
        let (corner, clip_size) = random.pick(&clips);
        let clip = &Area::new(corner, clip_size);
        let rect = Rect::new(x, y, w, h);
        let Some(picture) = Picture::new(rect, &style, mapping, (&rgba, size)) else {
            continue;
        };
        let texels = bytemuck::cast_slice(&rgba);
        let by_rows = paint(|canvas| picture.paint_rows(canvas, clip, mapping, texels));
        let by_pixels = paint(|canvas| picture.paint_each_pixel(canvas, clip, mapping));
        let channels = by_rows.as_bytes().iter().zip(by_pixels.as_bytes());
        for (at, (by_rows, by_pixels)) in channels.enumerate() {
            let (x, y) = (at / 4 % WIDTH as usize, at / 4 / WIDTH as usize);
            assert!(
                by_rows.abs_diff(*by_pixels) <= 2,
                "seed {seed}, ({x}, {y}): {by_rows} for {by_pixels}, {size:?} in {rect:?}, \
                 {style:?} {mapping:?}"
            );
        }
    }
}

#[test]
fn only_the_edge_of_a_round_picture_is_worked_out() {
    let size = [60, 60];
    let rgba = vec![255; 60 * 60 * 4];
    let mapping = Mapping::new(&Placement::default(), 1.0, [0, 0]);
    let style = ImageStyle::new(0, [0, 0, 60, 60]).with_radii(Radii::all(30.0));
    let rect = Rect::new(10.0, 5.0, 60.0, 60.0);
    let picture = Picture::new(rect, &style, mapping, (&rgba, size)).expect("a picture");
    let clip = Area::new([0, 0], [WIDTH, HEIGHT]);
    let draw = || drop(paint(|canvas| picture.paint(canvas, &clip, mapping)));
    let count = pixels_worked_out(draw);
    assert!(count < 60 * 7, "{count} pixels");
}

#[test]
fn an_image_as_large_as_it_is_shown_is_copied() {
    let size = [20, 10];
    let rgba: Vec<u8> = (0..200_u32).flat_map(|at| [at as u8, 9, 77, 255]).collect();
    let mapping = Mapping::new(&Placement::default(), 1.0, [0, 0]);
    let style = ImageStyle::new(0, [0, 0, 20, 10]);
    let rect = Rect::new(30.0, 20.0, 20.0, 10.0);
    let picture = Picture::new(rect, &style, mapping, (&rgba, size)).expect("a picture");
    let clip = Area::new([0, 0], [WIDTH, HEIGHT]);
    let mut bitmap = paint(|canvas| picture.paint(canvas, &clip, mapping));
    let mut canvas = Canvas::new(&mut bitmap);
    for (y, row) in (20..).zip(rgba.chunks_exact(20 * 4)) {
        let pixels = canvas.row(y, &(29..51));
        assert_eq!((pixels[0], pixels[21]), (GROUND, GROUND));
        assert_eq!(bytemuck::cast_slice::<u32, u8>(&pixels[1..21]), row);
    }
}

#[test]
fn each_pixel_at_an_edge_that_two_share_is_in_one_of_them() {
    let texel = [120, 60, 30, 128];
    let style = ImageStyle::new(0, [0, 0, 1, 1]);
    let clip = &Area::new([0, 0], [WIDTH, HEIGHT]);
    for turn in 0..3_000 {
        let turn = turn as f32;
        let radians = if turn < 1_000.0 { 0.0 } else { turn * 0.0031 };
        let place = Placement {
            offset: [turn * 0.013, turn * 0.0071],
            transform: Transform::around([40.0, 30.0], 0.6 + turn * 0.0003, radians),
            ..Placement::default()
        };
        let mapping = Mapping::new(&place, 1.0, [0, 0]);
        let bitmap = paint(|canvas| {
            for (x, y) in [(-88.0, -98.0), (40.0, -98.0), (-88.0, 30.0), (40.0, 30.0)] {
                let rect = Rect::new(x, y, 128.0, 128.0);
                let picture = Picture::new(rect, &style, mapping, (&texel, [1, 1]));
                picture.expect("a size").paint(canvas, clip, mapping);
            }
        });
        let first = &bitmap.as_bytes()[..4];
        let is_even = bitmap
            .as_bytes()
            .chunks_exact(4)
            .all(|pixel| pixel == first);
        assert!(
            is_even,
            "none is left out, and none painted twice: {place:?}"
        );
    }
}
