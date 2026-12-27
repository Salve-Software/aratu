//! Images made of others: a part of one, one of another size, turned, in a mirror, or over another.

use std::ops::Range;

use aratu_scene::Image;

use crate::resize::{Part, enlarge_part, shrink_part};

const QUARTER: f32 = 90.0;
const SQUARE: usize = 32;

const PART_BITS: u32 = 8;
const PART_MASK: i32 = 0xff;
const WHOLE: f32 = 256.0;
const EVERY_OTHER_CHANNEL: u32 = 0x00FF_00FF;
const HALVES: u32 = 0x0080_0080;

type Texel = [u8; 4];

fn texels(image: &Image) -> Vec<Texel> {
    let pixels = image.pixels();
    let (texels, _) = pixels.as_chunks::<4>();
    texels.to_vec()
}

fn of_texels([width, height]: [u32; 2], texels: &[Texel]) -> Image {
    Image::new(width, height, texels.as_flattened()).expect("as many texels as its size says")
}

/// Returns the part of an image in an area of its pixels, `[x, y, width, height]`; `None` if the
/// area has none of them.
pub fn crop(image: &Image, [x, y, width, height]: [u32; 4]) -> Option<Image> {
    let size = [image.width(), image.height()];
    let [x, y, wide, tall] = within([x, y, width, height], size)?;
    let pixels = image.pixels();
    let rows = pixels.chunks_exact(image.width() as usize * 4);
    let [first, length] = [x, wide].map(|side| side as usize * 4);
    let mut kept = Vec::with_capacity(length * tall as usize);
    for row in rows.skip(y as usize).take(tall as usize) {
        kept.extend_from_slice(&row[first..first + length]);
    }
    Image::new(wide, tall, kept)
}

/// Returns an image as a whole in another size, which need not have its shape. No side is made
/// shorter than a pixel.
pub fn resize(image: &Image, size: [u32; 2]) -> Image {
    let size = size.map(|side| side.max(1));
    let [whole, all] = [
        [0, 0, image.width(), image.height()],
        [0, 0, size[0], size[1]],
    ];
    resize_part(image, whole, size, all).expect("an image has pixels")
}

/// Returns a part of an image in another size, and of that only what is in a window. Both are areas
/// as those of `crop`, and `None` is returned if one of them has no pixels.
pub fn resize_part(
    image: &Image,
    part: [u32; 4],
    size: [u32; 2],
    window: [u32; 4],
) -> Option<Image> {
    let own = [image.width(), image.height()];
    let [x, y, wide, tall] = within(part, own)?;
    let [left, top, width, height] = within(window, size)?;
    if [wide, tall] == size {
        return match [x + left, y + top, width, height] {
            [0, 0, ..] if [width, height] == own => Some(image.clone()),
            shown => crop(image, shown),
        };
    }
    let pixels = image.pixels();
    let from = Part::new(&pixels, own[0], [x, y], [wide, tall]);
    let shown = [left..left + width, top..top + height];
    let less = [size[0].min(wide), size[1].min(tall)];
    let made = if less == size {
        shrink_part(from, size, shown)
    } else if less == [wide, tall] {
        enlarge_part(from, size, shown)
    } else {
        shrink_and_enlarge(from, [wide, tall], size, shown)
    };
    Image::new(width, height, made)
}

// One side gets shorter, and then the other longer.
fn shrink_and_enlarge(
    part: Part,
    own: [u32; 2],
    size: [u32; 2],
    window: [Range<u32>; 2],
) -> Vec<u8> {
    let is_less = [0, 1].map(|side| size[side] <= own[side]);
    let of_axis = |side: usize, shorter: Range<u32>, longer: Range<u32>| {
        if is_less[side] { shorter } else { longer }
    };
    let first = [0, 1].map(|side| of_axis(side, window[side].clone(), 0..own[side]));
    let between = first.clone().map(|side| side.end - side.start);
    let less = [0, 1].map(|side| size[side].min(own[side]));
    let shrunk = shrink_part(part, less, first);
    let then = [0, 1].map(|side| of_axis(side, 0..between[side], window[side].clone()));
    let size = [0, 1].map(|side| of_axis(side, 0..between[side], 0..size[side]).end);
    enlarge_part(Part::whole(&shrunk, between), size, then)
}

fn within([x, y, width, height]: [u32; 4], [wide, tall]: [u32; 2]) -> Option<[u32; 4]> {
    let width = width.min(wide.saturating_sub(x));
    let height = height.min(tall.saturating_sub(y));
    (width > 0 && height > 0).then_some([x, y, width, height])
}

/// Returns an image turned to the right. By other than quarters it takes the box around it, whose
/// corners are clear.
pub fn turn(image: &Image, degrees: f32) -> Image {
    let quarters = (degrees / QUARTER).rem_euclid(4.0);
    if quarters.fract() == 0.0 {
        turn_quarters(image, quarters as u32)
    } else {
        turn_freely(image, degrees.to_radians())
    }
}

fn turn_quarters(image: &Image, quarters: u32) -> Image {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let size = [image.width(), image.height()];
    let texels = texels(image);
    match quarters {
        1 => {
            let turned = placed(&texels, [width, height], |x, y| x * height + height - 1 - y);
            of_texels([size[1], size[0]], &turned)
        }
        2 => of_texels(size, &texels.iter().rev().copied().collect::<Vec<Texel>>()),
        3 => {
            let turned = placed(&texels, [width, height], |x, y| {
                (width - 1 - x) * height + y
            });
            of_texels([size[1], size[0]], &turned)
        }
        _ => image.clone(),
    }
}

// Goes over squares that the cache holds, as each row goes to a column.
fn placed(
    texels: &[Texel],
    [width, height]: [usize; 2],
    place: impl Fn(usize, usize) -> usize,
) -> Vec<Texel> {
    let mut placed = vec![[0; 4]; texels.len()];
    for top in (0..height).step_by(SQUARE) {
        for left in (0..width).step_by(SQUARE) {
            for y in top..(top + SQUARE).min(height) {
                let end = (left + SQUARE).min(width);
                let row = &texels[y * width..][left..end];
                for (x, texel) in (left..end).zip(row) {
                    placed[place(x, y)] = *texel;
                }
            }
        }
    }
    placed
}

fn turn_freely(image: &Image, radians: f32) -> Image {
    let (sin, cos) = radians.sin_cos();
    let [width, height] = [image.width(), image.height()].map(|side| side as f32);
    let wider = (width * cos).abs() + (height * sin).abs();
    let taller = (width * sin).abs() + (height * cos).abs();
    let size = [wider, taller].map(|side| (side - 0.01).ceil().max(1.0) as u32);
    let texels = texels(image);
    let sampled = Sampled {
        texels: &texels,
        size: [image.width() as usize, image.height() as usize],
    };
    let middle = size.map(|side| side as f32 / 2.0);
    let mut turned = Vec::with_capacity(size[0] as usize * size[1] as usize);
    for row in 0..size[1] {
        let y = row as f32 + 0.5 - middle[1];
        let from = [y * sin + width / 2.0, y * cos + height / 2.0];
        turned.extend((0..size[0]).map(|column| {
            let x = column as f32 + 0.5 - middle[0];
            sampled.at([from[0] + x * cos, from[1] - x * sin])
        }));
    }
    of_texels(size, &turned)
}

struct Sampled<'a> {
    texels: &'a [Texel],
    size: [usize; 2],
}

impl Sampled<'_> {
    // Between the centers of four texels, which are clear past the sides.
    fn at(&self, place: [f32; 2]) -> Texel {
        let [x, y] = place.map(|place| ((place - 0.5) * WHOLE).floor() as i32);
        let [left, top] = [x, y].map(|place| place >> PART_BITS);
        let [right_part, lower_part] = [x, y].map(|place| (place & PART_MASK).cast_unsigned());
        let [upper, lower] = [top, top + 1].map(|row| {
            let [one, other] = [left, left + 1].map(|column| self.texel(column, row));
            mix(one, other, right_part)
        });
        mix(upper, lower, lower_part).to_le_bytes()
    }

    fn texel(&self, x: i32, y: i32) -> u32 {
        let [x, y] = [x, y].map(|place| place.cast_unsigned() as usize);
        let is_inside = x < self.size[0] && y < self.size[1];
        let texel = is_inside.then(|| self.texels[y * self.size[0] + x]);
        u32::from_le_bytes(texel.unwrap_or_default())
    }
}

fn mix(one: u32, other: u32, part: u32) -> u32 {
    let channels = |shift: u32| {
        let [one, other] = [one, other].map(|texel| texel >> shift & EVERY_OTHER_CHANNEL);
        (one * (256 - part) + other * part + HALVES) >> 8 & EVERY_OTHER_CHANNEL
    };
    channels(0) | channels(8) << 8
}

/// Returns an image with its left side on the right.
pub fn mirror(image: &Image) -> Image {
    let texels = texels(image);
    let mut mirrored = Vec::with_capacity(texels.len());
    for row in texels.chunks_exact(image.width() as usize) {
        mirrored.extend(row.iter().rev());
    }
    of_texels([image.width(), image.height()], &mirrored)
}

/// Returns an image with another over it, as large as asked, at a place that may be past its sides.
pub fn draw_over(image: &Image, other: &Image, at: [i32; 2], size: [u32; 2]) -> Image {
    let over = resize(other, size);
    let (wide, over_texels) = (over.width() as usize, texels(&over));
    let mut drawn = texels(image);
    let width = image.width() as i32;
    for (y, row) in (at[1]..).zip(over_texels.chunks_exact(wide)) {
        if !(0..image.height() as i32).contains(&y) {
            continue;
        }
        for (x, texel) in (at[0]..).zip(row).filter(|(x, _)| (0..width).contains(x)) {
            let under = &mut drawn[(y * width + x) as usize];
            *under = blend(*under, *texel);
        }
    }
    of_texels([image.width(), image.height()], &drawn)
}

fn blend(under: Texel, over: Texel) -> Texel {
    let seen = 255 - u16::from(over[3]);
    std::array::from_fn(|channel| {
        let through = (u16::from(under[channel]) * seen + 127) / 255;
        (u16::from(over[channel]) + through).min(255) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_places(width: u32, height: u32) -> Image {
        let places = (0..height).flat_map(|y| (0..width).map(move |x| [x as u8, y as u8, 0, 255]));
        of_texels([width, height], &places.collect::<Vec<Texel>>())
    }

    fn places(image: &Image) -> Vec<[u8; 2]> {
        texels(image)
            .iter()
            .map(|texel| [texel[0], texel[1]])
            .collect()
    }

    fn even(width: u32, height: u32, texel: Texel) -> Image {
        of_texels([width, height], &vec![texel; (width * height) as usize])
    }

    #[test]
    fn a_part_of_an_image_is_cut_at_its_sides() {
        let image = with_places(4, 3);
        let part = crop(&image, [1, 1, 2, 2]).expect("a part");
        assert_eq!((part.width(), part.height()), (2, 2));
        assert_eq!(places(&part), [[1, 1], [2, 1], [1, 2], [2, 2]]);
        let corner = crop(&image, [3, 2, 9, u32::MAX]).expect("a corner");
        assert_eq!(places(&corner), [[3, 2]]);
        assert_eq!(crop(&image, [0, 0, 4, 3]), Some(image.clone()));
        for nothing in [[4, 0, 1, 1], [0, 3, 1, 1], [0, 0, 0, 5], [u32::MAX; 4]] {
            assert_eq!(crop(&image, nothing), None);
        }
    }

    #[test]
    fn an_image_turns_by_quarters_with_every_texel() {
        let image = with_places(3, 2);
        let right = turn(&image, 90.0);
        assert_eq!((right.width(), right.height()), (2, 3));
        assert_eq!(
            places(&right),
            [[0, 1], [0, 0], [1, 1], [1, 0], [2, 1], [2, 0]]
        );
        assert_eq!(turn(&right, 90.0), turn(&image, 180.0));
        assert_eq!(turn(&image, -90.0), turn(&image, 270.0));
        assert_eq!(turn(&turn(&image, 270.0), 450.0), image);
        assert_eq!(turn(&image, 720.0), image);
    }

    #[test]
    fn an_image_that_turns_freely_keeps_its_middle_and_clears_its_corners() {
        let image = even(40, 40, [200, 0, 0, 255]);
        let turned = turn(&image, 45.0);
        assert_eq!((turned.width(), turned.height()), (57, 57));
        let texels = texels(&turned);
        assert_eq!(texels[0], [0; 4]);
        assert_eq!(texels[28 * 57 + 28], [200, 0, 0, 255]);
        let covered = texels.iter().map(|texel| f64::from(texel[3]) / 255.0);
        let covered: f64 = covered.sum();
        assert!((covered - 1_600.0).abs() < 16.0, "{covered}");
        let little = turn(&with_places(9, 5), 0.0001);
        assert_eq!((little.width(), little.height()), (9, 5));
        assert_eq!(places(&little), places(&with_places(9, 5)));
    }

    #[test]
    fn a_mirror_changes_the_sides_of_each_row() {
        let image = with_places(3, 2);
        let mirrored = mirror(&image);
        assert_eq!(places(&mirrored)[..4], [[2, 0], [1, 0], [0, 0], [2, 1]]);
        assert_eq!(mirror(&mirrored), image);
    }

    #[test]
    fn an_image_takes_the_size_that_is_asked_for() {
        let image = even(20, 10, [90, 60, 30, 128]);
        for size in [[20, 10], [5, 40], [60, 3], [61, 33], [1, 1], [0, 7]] {
            let resized = resize(&image, size);
            let size = size.map(|side: u32| side.max(1));
            assert_eq!([resized.width(), resized.height()], size);
            assert_eq!(resized, even(size[0], size[1], [90, 60, 30, 128]));
        }
    }

    #[test]
    fn a_window_of_a_resized_part_has_the_pixels_of_the_whole() {
        let texel = |at: u32| (at * 7919 % 256) as u8;
        let noise = (0..31 * 23).flat_map(|at| [texel(at), texel(at + 1), texel(at + 2), 255]);
        let image = Image::new(31, 23, noise.collect::<Vec<u8>>()).expect("an image");
        let part = [5, 3, 20, 14];
        let cut = crop(&image, part).expect("a part");
        for size in [
            [7, 5],
            [60, 41],
            [9, 40],
            [47, 6],
            [20, 14],
            [20, 30],
            [200, 3],
        ] {
            let whole = resize(&cut, size);
            let all = [0, 0, size[0], size[1]];
            assert_eq!(resize_part(&image, part, size, all).as_ref(), Some(&whole));
            let window = [size[0] / 3, size[1] / 4, size[0] / 2, size[1] / 2];
            let shown = resize_part(&image, part, size, window);
            assert_eq!(shown, crop(&whole, window), "{size:?}");
        }
        assert_eq!(
            resize_part(&image, [31, 0, 5, 5], [9, 9], [0, 0, 9, 9]),
            None
        );
        assert_eq!(resize_part(&image, part, [9, 9], [9, 0, 1, 1]), None);
    }

    #[test]
    fn what_is_drawn_over_an_image_is_seen_through_and_cut_at_its_sides() {
        let ground = even(4, 2, [0, 0, 200, 255]);
        let veil = even(1, 1, [100, 0, 0, 128]);
        let drawn = draw_over(&ground, &veil, [-1, 1], [3, 5]);
        let [clear, mixed] = [[0, 0, 200, 255], [100, 0, 100, 255]];
        let expected = [clear, clear, clear, clear, mixed, mixed, clear, clear];
        assert_eq!(texels(&drawn), expected);
        assert_eq!(draw_over(&ground, &veil, [4, 0], [2, 2]), ground);
    }
}
