//! QR codes and bar codes, which an app shows, and reads in photos and with its camera.

mod bars;
mod elements;
mod qr;
mod scan;
#[cfg(test)]
mod tests;

use aratu_ui::Image;

pub use bars::bars;
pub use elements::{bar_code, qr_code};
pub use qr::QrGrid;

// The bars of a larger photo are looked for once more at half its size.
const LONGEST_SIDE_FOR_BARS: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeKind {
    /// The square one, of links and payments.
    Qr,
    /// The 13 digits of a product in a shop. One with the 12 of North America has a zero before them.
    Ean13,
    /// The 8 digits of a small product.
    Ean8,
    /// Letters and digits, as on parcels and tickets.
    Code128,
    /// Interleaved 2 of 5: an even number of digits, as on boxes and on the bills of Brazil.
    Itf,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Code {
    pub kind: CodeKind,
    pub text: String,
}

impl Code {
    pub fn new(kind: CodeKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
        }
    }
}

/// Returns the codes of these kinds in an image, each once. They may be turned, seen from the side and in a shadow. A
/// photo takes a while to decode, so do both in `background`.
pub fn read_codes(image: &Image, kinds: &[CodeKind]) -> Vec<Code> {
    let size = [image.width() as usize, image.height() as usize];
    let pixels = image.pixels();
    let pixels = pixels.as_chunks().0.iter();
    let luma: Vec<u8> = pixels.map(|pixel| luma_over_white(*pixel)).collect();
    Luma::new(&luma, size, size[0]).map_or_else(Vec::new, |luma| read_luma(luma, kinds))
}

fn luma_over_white([red, green, blue, alpha]: [u8; 4]) -> u8 {
    let [red, green, blue] = [red, green, blue].map(u32::from);
    let luma = (77 * red + 150 * green + 29 * blue) >> 8;
    (luma as u8).saturating_add(u8::MAX - alpha)
}

/// How bright an image is, with a byte for each pixel.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Luma<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
    stride: usize,
}

impl<'a> Luma<'a> {
    /// Takes rows that begin `stride` bytes apart. `None` if there are fewer bytes than that.
    pub fn new(pixels: &'a [u8], [width, height]: [usize; 2], stride: usize) -> Option<Self> {
        let is_whole = width > 0 && height > 0 && stride >= width;
        let needed = stride
            .checked_mul(height.checked_sub(1)?)?
            .checked_add(width)?;
        (is_whole && pixels.len() >= needed).then_some(Self {
            pixels,
            width,
            height,
            stride,
        })
    }

    fn row(&self, y: usize) -> &'a [u8] {
        &self.pixels[y * self.stride..][..self.width]
    }

    fn halved(&self) -> (Vec<u8>, [usize; 2]) {
        let size = [self.width / 2, self.height / 2];
        let mut pixels = Vec::with_capacity(size[0] * size[1]);
        for y in 0..size[1] {
            let rows = [self.row(2 * y), self.row(2 * y + 1)].map(|row| row.as_chunks::<2>().0);
            pixels.extend(rows[0].iter().zip(rows[1]).map(|(above, below)| {
                let sum = above
                    .iter()
                    .chain(below)
                    .map(|pixel| u16::from(*pixel))
                    .sum::<u16>();
                (sum / 4) as u8
            }));
        }
        (pixels, size)
    }
}

#[doc(hidden)]
pub fn read_luma(luma: Luma, kinds: &[CodeKind]) -> Vec<Code> {
    let image = scan::Image::new(luma);
    let mut codes = Vec::new();
    if kinds.contains(&CodeKind::Qr) {
        let texts = qr::find::find(image).into_iter();
        codes.extend(texts.map(|text| Code::new(CodeKind::Qr, text)));
    }
    if kinds.iter().any(|kind| *kind != CodeKind::Qr) {
        let found = bars::find(image, kinds);
        if found.is_empty() && luma.width.max(luma.height) > LONGEST_SIDE_FOR_BARS {
            let (pixels, size) = luma.halved();
            let without_qr: Vec<CodeKind> = kinds
                .iter()
                .copied()
                .filter(|kind| *kind != CodeKind::Qr)
                .collect();
            let halved = Luma::new(&pixels, size, size[0]);
            codes.extend(
                halved
                    .into_iter()
                    .flat_map(|luma| read_luma(luma, &without_qr)),
            );
        }
        codes.extend(found);
    }
    codes
}
