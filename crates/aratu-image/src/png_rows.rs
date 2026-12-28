//! Writes a PNG file from rows that come some at a time, so that no more of the image has to be there.

use std::io::{self, Write};

use png::{BitDepth, ColorType, Encoder, EncodingError};

const CHUNK: usize = 1 << 16;

/// The rows of a PNG file that is being written.
pub struct PngRows<'a> {
    file: &'a mut dyn Write,
    straight: Vec<u8>,
}

impl PngRows<'_> {
    /// Adds rows of RGBA pixels with premultiplied alpha, top to bottom.
    pub fn add(&mut self, rows: &[u8]) -> io::Result<()> {
        for row in rows.chunks_exact(self.straight.len()) {
            self.straight.copy_from_slice(row);
            unpremultiply(&mut self.straight);
            self.file.write_all(&self.straight)?;
        }
        Ok(())
    }
}

/// Writes a PNG file of a width and a height. `add_rows` gives all of its rows.
pub fn write_png(
    file: impl Write,
    [width, height]: [u32; 2],
    add_rows: impl FnOnce(&mut PngRows<'_>) -> io::Result<()>,
) -> io::Result<()> {
    let mut encoder = Encoder::new(file, width, height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(cause)?;
    let mut stream = writer.stream_writer_with_size(CHUNK).map_err(cause)?;
    add_rows(&mut PngRows {
        file: &mut stream,
        straight: vec![0; width as usize * 4],
    })?;
    stream.finish().map_err(cause)?;
    writer.finish().map_err(cause)
}

fn cause(error: EncodingError) -> io::Error {
    match error {
        EncodingError::IoError(error) => error,
        other => io::Error::other(other),
    }
}

fn unpremultiply(rgba: &mut [u8]) {
    for texel in rgba.chunks_exact_mut(4) {
        let alpha = u16::from(texel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut texel[..3] {
            let straight = (u16::from(*channel) * 255 + alpha / 2) / alpha;
            *channel = straight.min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Size, decode};

    #[test]
    fn rows_that_come_some_at_a_time_are_one_image() {
        let rows: Vec<u8> = (0..5 * 7 * 4)
            .map(|at| if at % 4 == 3 { 255 } else { at as u8 })
            .collect();
        let mut file = Vec::new();
        let written = write_png(&mut file, [5, 7], |image| {
            let (first, others) = rows.split_at(5 * 4 * 3);
            image.add(first)?;
            image.add(others)
        });
        assert!(written.is_ok());
        let image = decode(&file, Size::Whole, None).expect("a PNG");
        assert_eq!(*image.pixels(), rows);
    }

    #[test]
    fn a_disk_that_is_full_is_told_as_such() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let written = write_png(Full, [1, 1], |rows| rows.add(&[0; 4]));
        let kind = written.map_err(|error| error.kind());
        assert_eq!(kind, Err(io::ErrorKind::StorageFull));
    }

    #[test]
    fn an_image_without_all_of_its_rows_is_none() {
        let written = write_png(Vec::new(), [2, 3], |rows| rows.add(&[0; 16]));
        assert!(written.is_err());
    }
}
