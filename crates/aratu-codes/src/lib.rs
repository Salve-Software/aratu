//! QR codes and bar codes, which an app shows, and reads in photos and with its camera.

mod qr;
mod scan;
#[cfg(test)]
mod tests;

pub use qr::QrGrid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeKind {
    /// The square one, of links and payments.
    Qr,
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
}

#[doc(hidden)]
pub fn read_luma(luma: Luma, kinds: &[CodeKind]) -> Vec<Code> {
    let image = scan::Image::new(luma);
    let mut codes = Vec::new();
    if kinds.contains(&CodeKind::Qr) {
        let texts = qr::find::find(image).into_iter();
        codes.extend(texts.map(|text| Code::new(CodeKind::Qr, text)));
    }
    codes
}
