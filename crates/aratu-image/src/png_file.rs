//! Reads PNG files row by row, so that a large one that is shown small is never in memory as a whole.

use std::io::Cursor;

use aratu_scene::Image;
use png::{ColorType, Decoder, Reader, Transformations};

use crate::Error;
use crate::resize::{Shrinker, Texel};

type File<'a> = Reader<Cursor<&'a [u8]>>;

pub(crate) fn read(
    bytes: &[u8],
    size: &dyn Fn(u32, u32) -> (u32, u32),
) -> Result<(Image, [u32; 2]), Error> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut file = decoder.read_info()?;
    let own = [file.info().width, file.info().height];
    let (width, height) = size(own[0], own[1]);
    let color = file.output_color_type().0;
    let pixels = if own == [width, height] {
        let mut texels = Vec::with_capacity(own[0] as usize * own[1] as usize);
        each_row(&mut file, |row| add_texels(color, row, &mut texels))?;
        texels.into_flattened()
    } else {
        let mut shrinker = Shrinker::new(own, [width, height], [0..width, 0..height]);
        let mut texels = Vec::with_capacity(own[0] as usize);
        each_row(&mut file, |row| {
            texels.clear();
            add_texels(color, row, &mut texels);
            shrinker.push(&texels);
        })?;
        shrinker.finish()
    };
    let image = Image::new(width, height, pixels).ok_or(Error::Empty)?;
    Ok((image, own))
}

// The rows of an interlaced file come in no order, so that one is read as a whole.
fn each_row(file: &mut File<'_>, mut take: impl FnMut(&[u8])) -> Result<(), Error> {
    if !file.info().interlaced {
        while let Some(row) = file.next_row()? {
            take(row.data());
        }
        return Ok(());
    }
    let mut all = vec![0; file.output_buffer_size().ok_or(Error::Empty)?];
    let frame = file.next_frame(&mut all)?;
    let rows = all[..frame.buffer_size()].chunks_exact(frame.line_size);
    rows.for_each(take);
    Ok(())
}

fn add_texels(color: ColorType, row: &[u8], texels: &mut Vec<Texel>) {
    match color {
        ColorType::Rgba => {
            let row = row.as_chunks().0.iter();
            texels.extend(
                row.map(|[red, green, blue, alpha]| premultiplied([*red, *green, *blue, *alpha])),
            );
        }
        ColorType::Rgb => {
            let row = row.as_chunks().0.iter();
            texels.extend(row.map(|[red, green, blue]| [*red, *green, *blue, 255]));
        }
        ColorType::GrayscaleAlpha => {
            let row = row.as_chunks().0.iter();
            texels
                .extend(row.map(|[light, alpha]| premultiplied([*light, *light, *light, *alpha])));
        }
        ColorType::Grayscale | ColorType::Indexed => {
            texels.extend(row.iter().map(|light| [*light, *light, *light, 255]));
        }
    }
}

fn premultiplied([red, green, blue, alpha]: Texel) -> Texel {
    let [red, green, blue] = [red, green, blue].map(|channel| part_of(channel, alpha));
    [red, green, blue, alpha]
}

// `channel * alpha / 255` to the nearest, without a division.
pub(crate) fn part_of(channel: u8, alpha: u8) -> u8 {
    let product = u16::from(channel) * u16::from(alpha) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_is_premultiplied_to_the_nearest_level() {
        for (channel, alpha) in (0..=255_u8).flat_map(|one| (0..=255_u8).map(move |two| (one, two)))
        {
            let exact = f64::from(channel) * f64::from(alpha) / 255.0;
            assert_eq!(
                f64::from(part_of(channel, alpha)),
                exact.round(),
                "{channel} {alpha}"
            );
        }
    }

    fn file(color: ColorType, is_interlaced: bool) -> Vec<u8> {
        let channels = color.samples();
        let texels: Vec<u8> = (0..31 * 23 * channels)
            .map(|at| (at * 37 % 251) as u8)
            .collect();
        let mut bytes = Vec::new();
        let mut info = png::Info::with_size(31, 23);
        info.interlaced = is_interlaced;
        info.color_type = color;
        info.bit_depth = png::BitDepth::Eight;
        let encoder = png::Encoder::with_info(&mut bytes, info).expect("a kind of file");
        let mut writer = encoder.write_header().expect("a header");
        writer.write_image_data(&texels).expect("the texels");
        writer.finish().expect("the end");
        bytes
    }

    #[test]
    fn a_file_read_small_has_the_pixels_of_the_whole_one_made_smaller() {
        let colors = [
            ColorType::Rgba,
            ColorType::Rgb,
            ColorType::GrayscaleAlpha,
            ColorType::Grayscale,
        ];
        for color in colors {
            let bytes = file(color, false);
            let (whole, own) = read(&bytes, &|width, height| (width, height)).expect("a PNG");
            assert_eq!(own, [31, 23]);
            for (width, height) in [(30, 22), (17, 11), (5, 3), (31, 4)] {
                let (small, own) = read(&bytes, &|_, _| (width, height)).expect("a PNG");
                assert_eq!(
                    (own, small.width(), small.height()),
                    ([31, 23], width, height)
                );
                let expected = crate::resize(&whole, [width, height]);
                assert!(
                    *small.pixels() == *expected.pixels(),
                    "{color:?} in {width} by {height}"
                );
            }
        }
    }
}
