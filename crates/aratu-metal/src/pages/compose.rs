//! Puts the letters of a run together, in its color.

use aratu_scene::{Atlas, Rgba};

use super::RunContent;

pub(super) type Texel = [u8; 4];

pub(super) trait Texels {
    fn row(&mut self, at: [usize; 2], width: usize) -> &mut [Texel];
}

pub(super) fn compose(
    texels: &mut impl Texels,
    region: [u16; 4],
    atlas: &Atlas,
    run: RunContent,
    opacities: &mut Vec<u8>,
) {
    let across = atlas.size().0 as usize;
    let [left, top, wide, tall] = region.map(usize::from);
    let Rgba([.., alpha]) = run.color;
    opacities.clear();
    opacities.resize(wide * tall, 0);
    for letter in run.glyphs {
        let [from_x, from_y, width, height] = letter.region.map(usize::from);
        let [x, y] = letter.at.map(usize::from);
        let (width, height) = (width.min(wide - x), height.min(tall - y));
        for row in 0..height {
            let coverage = &atlas.pixels()[(from_y + row) * across + from_x..][..width];
            blend_over(
                &mut opacities[(y + row) * wide + x..][..width],
                coverage,
                alpha,
            );
        }
    }
    for beyond in [top - 1, top + tall] {
        texels.row([left - 1, beyond], wide + 2).fill([0; 4]);
    }
    for (row, opacities) in (top..).zip(opacities.chunks_exact(wide)) {
        let line = texels.row([left - 1, row], wide + 2);
        (line[0], line[wide + 1]) = ([0; 4], [0; 4]);
        colorize(&mut line[1..=wide], opacities, run.color);
    }
}

fn multiply(value: u8, of: u8) -> u8 {
    let product = u16::from(value) * u16::from(of) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

fn blend_over(opacities: &mut [u8], coverage: &[u8], alpha: u8) {
    for (under, &coverage) in opacities.iter_mut().zip(coverage) {
        let over = multiply(coverage, alpha);
        *under = over + multiply(*under, 255 - over);
    }
}

fn colorize(texels: &mut [Texel], opacities: &[u8], Rgba([red, green, blue, _]): Rgba) {
    for (texel, &opacity) in texels.iter_mut().zip(opacities) {
        *texel = [
            multiply(blue, opacity),
            multiply(green, opacity),
            multiply(red, opacity),
            opacity,
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_that_overlap_blend_as_if_drawn_one_after_the_other() {
        let laid = |layers: &[u8], alpha: u8| {
            let mut opacities = [0; 20];
            for coverage in layers {
                blend_over(&mut opacities, &[*coverage; 20], alpha);
            }
            let mut texels = [Texel::default(); 20];
            colorize(&mut texels, &opacities, Rgba([200, 0, 0, alpha]));
            assert_eq!(texels, [texels[0]; 20]);
            texels[0]
        };
        assert_eq!(laid(&[128], 255), [0, 0, 100, 128]);
        assert_eq!(laid(&[255], 128), [0, 0, 100, 128]);
        assert_eq!(laid(&[128, 0], 255), [0, 0, 100, 128]);
        assert_eq!(laid(&[128, 255], 255), [0, 0, 200, 255]);
        assert_eq!(laid(&[128, 128], 255), [0, 0, 151, 192], "half of the rest");
        assert_eq!(laid(&[255, 255], 128), [0, 0, 151, 192]);
    }

    #[test]
    fn a_share_is_rounded_to_the_nearest() {
        for value in 0..=255_u8 {
            for of in 0..=255_u8 {
                let exact = f64::from(value) * f64::from(of) / 255.0;
                assert_eq!(multiply(value, of), exact.round() as u8, "{value} of {of}");
            }
        }
    }
}
