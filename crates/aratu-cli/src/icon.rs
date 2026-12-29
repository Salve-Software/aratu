//! The icon of the app, drawn in the shapes that the systems expect.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use aratu_image::Size;

const LARGEST_SIDE: u32 = 1024;
// The grid of the icons of macOS has the art in 824 of 1,024 points.
const MACOS_SHARE: f32 = 824.0 / 1024.0;
const MACOS_RADIUS: f32 = 0.225;
// An adaptive icon of Android shows 72 of its 108 points.
const ANDROID_SHARE: f32 = 72.0 / 108.0;

pub(crate) struct Icon(Vec<u8>);

impl Icon {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let name = || path.display().to_string();
        let icon = Self(fs::read(path).with_context(name)?);
        icon.pixels(LARGEST_SIDE).with_context(name)?;
        Ok(icon)
    }

    fn pixels(&self, side: u32) -> Result<Pixels> {
        let image = aratu_image::decode(&self.0, Size::Within(side, side), None)?;
        ensure!(
            [image.width(), image.height()] == [side; 2],
            "an icon is an SVG or a PNG of at least {LARGEST_SIDE} by {LARGEST_SIDE} pixels"
        );
        let pixels = image.pixels();
        let (texels, _) = pixels.as_chunks();
        Ok(Pixels {
            side,
            texels: texels.to_vec(),
        })
    }

    pub(crate) fn for_ios(&self, side: u32) -> Result<Vec<u8>> {
        let mut pixels = self.pixels(side)?;
        for texel in &mut pixels.texels {
            let white = 255 - texel[3];
            *texel = texel.map(|channel| channel.saturating_add(white));
        }
        pixels.to_png()
    }

    pub(crate) fn for_macos(&self, side: u32) -> Result<Vec<u8>> {
        let art = self.pixels((side as f32 * MACOS_SHARE).round() as u32)?;
        let mut pixels = art.centered_in(side, |_| [0; 4]);
        let half = art.side as f32 / 2.0;
        let straight = half * (1.0 - 2.0 * MACOS_RADIUS);
        let radius = half - straight;
        let middle = (side - art.side) as f32 / 2.0 + half;
        for (index, texel) in pixels.texels.iter_mut().enumerate() {
            let at = [index as u32 % side, index as u32 / side];
            let [x, y] = at.map(|at| ((at as f32 + 0.5 - middle).abs() - straight).max(0.0));
            let coverage = (radius + 0.5 - x.hypot(y)).clamp(0.0, 1.0);
            *texel = texel.map(|channel| (f32::from(channel) * coverage).round() as u8);
        }
        pixels.to_png()
    }

    pub(crate) fn for_android(&self, side: u32) -> Result<Vec<u8>> {
        let art = self.pixels((side as f32 * ANDROID_SHARE).round() as u32)?;
        let nearest = |at| art.texel(at);
        art.centered_in(side, nearest).to_png()
    }
}

struct Pixels {
    side: u32,
    texels: Vec<[u8; 4]>,
}

impl Pixels {
    fn texel(&self, at: [i32; 2]) -> [u8; 4] {
        let [x, y] = at.map(|at| at.clamp(0, self.side as i32 - 1) as usize);
        self.texels[y * self.side as usize + x]
    }

    fn centered_in(&self, side: u32, outside: impl Fn([i32; 2]) -> [u8; 4]) -> Self {
        let margin = (side - self.side) as i32 / 2;
        let inside = 0..self.side as i32;
        let texel = |index| {
            let at = [index % side, index / side].map(|at| at as i32 - margin);
            if at.iter().all(|at| inside.contains(at)) {
                self.texel(at)
            } else {
                outside(at)
            }
        };
        Self {
            side,
            texels: (0..side * side).map(texel).collect(),
        }
    }

    fn to_png(&self) -> Result<Vec<u8>> {
        to_png(&self.texels, [self.side; 2])
    }
}

pub(crate) fn to_png(texels: &[[u8; 4]], [width, height]: [u32; 2]) -> Result<Vec<u8>> {
    let straight = |[r, g, b, a]: [u8; 4]| {
        let divide = |channel: u8| match a {
            0 => 0,
            _ => (u32::from(channel) * 255 / u32::from(a)).min(255) as u8,
        };
        [divide(r), divide(g), divide(b), a]
    };
    let is_opaque = texels.iter().all(|texel| texel[3] == 255);
    let channels = if is_opaque { 3 } else { 4 };
    let texels = texels.iter().map(|texel| straight(*texel));
    let bytes: Vec<u8> = texels
        .flat_map(|texel| texel.into_iter().take(channels))
        .collect();

    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(if is_opaque {
        png::ColorType::Rgb
    } else {
        png::ColorType::Rgba
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.write_header()?.write_image_data(&bytes)?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = b"<svg viewBox='0 0 2 2'><path d='M0 0h1v2H0z' fill='#f00'/>
        <path d='M1 0h1v2H1z' fill='#00f' opacity='.5'/></svg>";

    fn decoded(png: Vec<u8>) -> impl Fn(u32, u32) -> [u8; 4] {
        let image = aratu_image::decode(&png, Size::Whole, None).expect("a PNG");
        move |x, y| {
            let at = ((y * image.width() + x) * 4) as usize;
            image.pixels()[at..at + 4].try_into().expect("four bytes")
        }
    }

    #[test]
    fn the_icon_of_ios_is_on_white() {
        let texel = decoded(Icon(HALVES.to_vec()).for_ios(8).expect("a PNG"));
        assert_eq!(texel(1, 4), [255, 0, 0, 255]);
        assert_eq!(texel(6, 4), [127, 127, 255, 255]);
    }

    #[test]
    fn the_icon_of_macos_is_a_rounded_square_with_a_margin() {
        let texel = decoded(Icon(HALVES.to_vec()).for_macos(64).expect("a PNG"));
        assert_eq!(texel(2, 32), [0; 4], "the margin");
        assert_eq!(texel(7, 7), [0; 4], "the corner of the art");
        assert_eq!(texel(8, 32), [255, 0, 0, 255]);
        assert_eq!(texel(31, 7), [255, 0, 0, 255]);
    }

    #[test]
    fn the_icon_of_android_extends_its_edges() {
        let texel = decoded(Icon(HALVES.to_vec()).for_android(108).expect("a PNG"));
        assert_eq!(texel(0, 0), [255, 0, 0, 255]);
        assert_eq!(texel(53, 54), [255, 0, 0, 255]);
        assert_eq!(texel(54, 54), texel(107, 107));
    }

    #[test]
    fn a_small_or_wide_picture_is_refused() {
        let wide = b"<svg viewBox='0 0 2 1'><path d='M0 0h2v1H0z'/></svg>";
        assert!(Icon(wide.to_vec()).pixels(64).is_err());
        let small = Icon(HALVES.to_vec()).for_ios(16).expect("a PNG");
        assert!(Icon(small).pixels(64).is_err());
    }
}
