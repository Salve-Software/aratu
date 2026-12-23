//! Colors, and how one covers another. All have premultiplied alpha.

use aratu_scene::Rgba;

const OPAQUE: u32 = 0xff00_0000;
const EVEN_BYTES: u32 = 0x00ff_00ff;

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
    fn a_clear_color_changes_nothing_and_an_opaque_one_hides_all() {
        let mut row = [packed([9, 8, 7, 255]); 3];
        fill(&mut row, 0);
        assert_eq!(row, [packed([9, 8, 7, 255]); 3]);
        fill(&mut row[1..], packed([1, 2, 3, 255]));
        assert_eq!(row[0], packed([9, 8, 7, 255]));
        assert_eq!(row[1..], [packed([1, 2, 3, 255]); 2]);
    }
}
