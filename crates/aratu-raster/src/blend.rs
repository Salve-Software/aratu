//! Colors, and how one covers another. All have premultiplied alpha.

use aratu_scene::Rgba;

const OPAQUE: u32 = 0xff00_0000;
const TEXELS_AT_ONCE: usize = 16;
pub(crate) const EVEN_BYTES: u32 = 0x00ff_00ff;

pub(crate) type Color = [f32; 4];

pub(crate) fn packed([r, g, b, a]: [u8; 4]) -> u32 {
    u32::from_le_bytes([r, g, b, a])
}

pub(crate) fn premultiplied(Rgba([r, g, b, a]): Rgba, opacity: f32) -> Color {
    let alpha = f32::from(a) / 255.0;
    let [r, g, b] = [r, g, b].map(|channel| f32::from(channel) / 255.0 * alpha * opacity);
    [r, g, b, alpha * opacity]
}

pub(crate) fn unpacked(color: u32) -> Color {
    color
        .to_le_bytes()
        .map(|channel| f32::from(channel) / 255.0)
}

pub(crate) fn pack(color: Color) -> u32 {
    packed(color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
}

pub(crate) fn mix(from: Color, to: Color, part: f32) -> Color {
    let mut mixed = from;
    for (channel, to) in mixed.iter_mut().zip(to) {
        *channel += (to - *channel) * part;
    }
    mixed
}

fn scaled_pair(pair: u32, by: u32) -> u32 {
    let product = pair * by + 0x0080_0080;
    ((product + ((product >> 8) & EVEN_BYTES)) >> 8) & EVEN_BYTES
}

pub(crate) fn scaled(color: u32, by: u32) -> u32 {
    scaled_pair(color & EVEN_BYTES, by) | scaled_pair((color >> 8) & EVEN_BYTES, by) << 8
}

pub(crate) fn over(below: u32, color: u32) -> u32 {
    color + scaled(below, 255 - (color >> 24))
}

pub(crate) fn fill(row: &mut [u32], color: u32) {
    if color & OPAQUE == OPAQUE {
        row.fill(color);
    } else if color != 0 {
        for pixel in row {
            *pixel = over(*pixel, color);
        }
    }
}

pub(crate) fn fill_each(row: &mut [u32], colors: &[u32]) {
    for (pixel, color) in row.iter_mut().zip(colors) {
        *pixel = over(*pixel, *color);
    }
}

fn whole_at_most(pair: u32) -> u32 {
    let past = (pair >> 8) & 0x0001_0001;
    (pair | ((past << 8) - past)) & EVEN_BYTES
}

// What an app gives may have more of a channel than of alpha.
pub(crate) fn texel_over(below: u32, texel: u32) -> u32 {
    let through = 255 - (texel >> 24);
    let [even, odd] = [0, 8].map(|shift| {
        let [below, texel] = [below, texel].map(|color| (color >> shift) & EVEN_BYTES);
        whole_at_most(texel + scaled_pair(below, through))
    });
    even | odd << 8
}

pub(crate) fn fill_texels(row: &mut [u32], texels: &[u32], opacity: u32) {
    let (parts, rest) = row.as_chunks_mut::<TEXELS_AT_ONCE>();
    let (texels, last) = texels.as_chunks::<TEXELS_AT_ONCE>();
    for (pixels, texels) in parts.iter_mut().zip(texels) {
        let least = texels
            .iter()
            .fold(u32::MAX, |least, texel| least.min(*texel));
        let most = texels.iter().fold(0, |most, texel| most.max(*texel));
        let has_no_clear_one = least >= OPAQUE;
        if has_no_clear_one && opacity == 255 {
            *pixels = *texels;
        } else if most > 0 {
            fill_each_texel(pixels, texels, opacity);
        }
    }
    fill_each_texel(rest, last, opacity);
}

fn fill_each_texel(row: &mut [u32], texels: &[u32], opacity: u32) {
    let pairs = row.iter_mut().zip(texels);
    if opacity == 255 {
        pairs.for_each(|(pixel, texel)| *pixel = texel_over(*pixel, *texel));
    } else {
        pairs.for_each(|(pixel, texel)| *pixel = texel_over(*pixel, scaled(*texel, opacity)));
    }
}

pub(crate) fn fill_masked<'a>(
    pixels: impl IntoIterator<Item = &'a mut u32>,
    masks: impl Iterator<Item = &'a u8>,
    color: u32,
) {
    for (pixel, mask) in pixels.into_iter().zip(masks) {
        *pixel = over(*pixel, scaled(color, u32::from(*mask)));
    }
}

pub(crate) fn put(pixel: &mut u32, color: Color, coverage: f32) {
    let below = unpacked(*pixel);
    let through = 1.0 - color[3] * coverage;
    let mut blended = color;
    for (channel, below) in blended.iter_mut().zip(below) {
        *channel = *channel * coverage + below * through;
    }
    *pixel = pack(blended);
}

pub(crate) fn mixed(from: u32, to: u32, part: u32) -> u32 {
    scaled(from, 255 - part) + scaled(to, part)
}

pub(crate) fn erase(pixel: &mut u32, coverage: f32) {
    *pixel = pack(unpacked(*pixel).map(|channel| channel * (1.0 - coverage)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_blend_two_at_a_time_as_they_do_alone() {
        for (below, color) in (0..=u8::MAX).flat_map(|a| (0..=u8::MAX).map(move |b| (a, b))) {
            let through = 255 - u32::from(color);
            let alone = (f64::from(below) * f64::from(through) / 255.0).round() as u8 + color;
            let blended = over(packed([below; 4]), packed([color; 4]));
            assert_eq!(blended, packed([alone; 4]), "{color} over {below}");
        }
    }

    #[test]
    fn a_texel_with_more_color_than_alpha_adds_up_to_white_at_most() {
        for (below, channel) in (0..=u8::MAX).flat_map(|a| (0..=u8::MAX).map(move |b| (a, b))) {
            for alpha in [0, 1, 90, 128, 254, 255] {
                let through = f64::from(255 - alpha) / 255.0;
                let alone = channel.saturating_add((f64::from(below) * through).round() as u8);
                let blended = texel_over(packed([below; 4]), packed([channel, 0, channel, alpha]));
                let [r, _, b, _] = blended.to_le_bytes();
                assert_eq!([r, b], [alone; 2], "{channel} and {alpha} over {below}");
            }
        }
    }

    #[test]
    fn many_texels_together_are_painted_as_each_of_them() {
        let kinds = [
            packed([9, 80, 200, 255]),
            packed([0; 4]),
            packed([40, 9, 77, 90]),
        ];
        for (seed, opacity) in (0..27).flat_map(|seed| [255, 100].map(|by| (seed, by))) {
            let kind = |at: usize| match at / TEXELS_AT_ONCE {
                0 => seed % 3,
                1 => seed / 3 % 3,
                _ => at % (1 + seed / 9),
            };
            let texels: Vec<u32> = (0..53).map(|at| kinds[kind(at)]).collect();
            let before: Vec<u32> = (0..53).map(|at| packed([at, 7, 99, 255])).collect();
            let (mut together, mut alone) = (before.clone(), before);
            fill_texels(&mut together, &texels, opacity);
            for (pixel, texel) in alone.iter_mut().zip(&texels) {
                *pixel = texel_over(*pixel, scaled(*texel, opacity));
            }
            assert_eq!(together, alone, "{seed} at {opacity}");
        }
    }

    #[test]
    fn a_clear_color_changes_nothing_and_an_opaque_one_hides_all() {
        let mut row = [packed([9, 8, 7, 255]); 3];
        fill(&mut row, 0);
        assert_eq!(row, [packed([9, 8, 7, 255]); 3]);
        fill(&mut row[1..], packed([1, 2, 3, 255]));
        assert_eq!(row[0], packed([9, 8, 7, 255]));
        assert_eq!(row[1..], [packed([1, 2, 3, 255]); 2]);
    }
}
