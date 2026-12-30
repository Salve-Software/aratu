//! QR codes, of each version and with each level of error correction (ISO/IEC 18004).

mod codewords;
pub(crate) mod find;
mod finders;
mod perspective;
mod read;
mod version;
mod write;

/// A QR code as its modules, for what draws one by itself. An app shows it with `qr_code`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrGrid {
    size: usize,
    dark: Vec<bool>,
}

impl QrGrid {
    fn empty(size: usize) -> Self {
        Self {
            size,
            dark: vec![false; size * size],
        }
    }

    /// Returns how many modules are across and down, without the margin of four that belongs around them.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Returns whether a module is dark, counted from the left and from the top.
    pub fn is_dark(&self, [x, y]: [usize; 2]) -> bool {
        self.dark[y * self.size + x]
    }

    fn set(&mut self, [x, y]: [usize; 2], is_dark: bool) {
        self.dark[y * self.size + x] = is_dark;
    }

    fn fill(&mut self, [left, top]: [usize; 2], [width, height]: [usize; 2]) {
        for y in top..top + height {
            self.dark[y * self.size + left..][..width].fill(true);
        }
    }

    fn mirrored(&self) -> Self {
        let mut mirrored = Self::empty(self.size);
        for (at, is_dark) in self.dark.iter().enumerate() {
            mirrored.set([at / self.size, at % self.size], *is_dark);
        }
        mirrored
    }
}
