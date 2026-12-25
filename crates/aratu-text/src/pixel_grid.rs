//! The pixels that a text is laid out in, and letters as wide as whole ones, as a `TextView` has
//! them.

use crate::words::OFFSET_UNITS;

// FreeType tells a width in these parts of a pixel, and HarfBuzz the kerning in those of Android.
const PARTS_OF_WIDTH: f32 = 64.0;
const PARTS_OF_KERNING: f32 = 256.0;

// Pixels turned into points and back may be a little less than they were.
const ROUNDING_ERROR: f32 = 1.0 / 1024.0;
const MORE_THAN_ROUNDING_ERROR: f32 = 1.0 + 1.0 / 1_048_576.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PixelGrid {
    scale: f32,
    size: f32,
    ems_per_pixel: f32,
    snaps_letters: bool,
}

impl PixelGrid {
    pub(crate) fn new(size: f32, scale: f32, snaps_letters: bool) -> Self {
        let size = size * scale;
        Self {
            scale,
            size: if snaps_letters { below(size) } else { size },
            ems_per_pixel: 1.0 / size,
            snaps_letters,
        }
    }

    pub(crate) fn snaps_letters(&self) -> bool {
        self.snaps_letters
    }

    pub(crate) fn font_size(&self) -> f32 {
        self.size
    }

    pub(crate) fn letter_width(&self, ems: f32) -> f32 {
        let parts = (ems * self.size * PARTS_OF_WIDTH).round();
        (parts / PARTS_OF_WIDTH + 0.5).floor()
    }

    pub(crate) fn kerning(&self, units: i16) -> f32 {
        let parts = f32::from(units) / OFFSET_UNITS * self.size * PARTS_OF_KERNING;
        (parts + 0.5).floor() / PARTS_OF_KERNING
    }

    pub(crate) fn to_ems(self, pixels: f32) -> f32 {
        pixels * self.ems_per_pixel
    }

    pub(crate) fn to_points(self, pixels: f32) -> f32 {
        pixels / self.scale
    }

    pub(crate) fn to_pixels(self, points: f32) -> f32 {
        let pixels = points * self.scale;
        if self.snaps_letters {
            (pixels * PARTS_OF_KERNING).round() / PARTS_OF_KERNING
        } else {
            pixels
        }
    }

    pub(crate) fn row_start(self, room: f32, taken: f32, is_centered: bool) -> f32 {
        let room = self.to_pixels(room);
        let taken = self.to_pixels(taken).floor();
        let start = if is_centered {
            f32::midpoint(room - taken, taken % 2.0).floor()
        } else {
            room - taken
        };
        self.to_points(start.max(0.0))
    }
}

pub(crate) fn widen(limit: f32) -> f32 {
    (limit * MORE_THAN_ROUNDING_ERROR).min(f32::MAX)
}

fn below(pixels: f32) -> f32 {
    (pixels + ROUNDING_ERROR).floor().max(1.0)
}

pub(crate) fn nearest(pixels: f32) -> f32 {
    (pixels + 0.5 + ROUNDING_ERROR).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: f32 = 2.625;
    const UNITS_PER_EM: f32 = 2048.0;

    fn grid(pixels: f32) -> PixelGrid {
        PixelGrid::new(pixels / SCALE, SCALE, true)
    }

    #[test]
    fn a_letter_is_as_wide_as_on_android() {
        for (units, size, pixels) in [
            (1114.0, 36.0, 20.0),
            (1114.0, 36.75, 20.0),
            (1086.0, 36.75, 19.0),
            (1086.0, 37.0, 20.0),
            (1151.0, 8.0, 5.0),
            (1251.0, 9.0, 6.0),
            (716.0, 10.0, 4.0),
            (1131.0, 28.0, 15.0),
            (694.0, 28.0, 9.0),
            (0.0, 36.0, 0.0),
        ] {
            let width = grid(size).letter_width(units / UNITS_PER_EM);
            assert_eq!(width, pixels, "{units} units at {size} pixels");
        }
    }

    #[test]
    fn kerning_is_in_parts_of_a_pixel_as_on_android() {
        for (units, size, pixels) in [
            (-42.0, 36.75, -189.0 / 256.0),
            (-15.0, 31.5, -58.0 / 256.0),
            (0.0, 36.0, 0.0),
        ] {
            let kerning = (units / UNITS_PER_EM * OFFSET_UNITS) as i16;
            assert_eq!(
                grid(size).kerning(kerning),
                pixels,
                "{units} units at {size}"
            );
        }
    }

    #[test]
    fn a_row_starts_where_that_of_a_text_view_does() {
        for (room, taken, middle, end) in [
            (200.0, 53.0, 74.0, 147.0),
            (201.0, 53.0, 74.0, 148.0),
            (200.0, 98.261_72, 51.0, 102.0),
            (201.0, 98.261_72, 51.0, 103.0),
            (200.0, 95.718_75, 53.0, 105.0),
            (50.0, 53.0, 0.0, 0.0),
        ] {
            let [room_in_points, taken_in_points] = [room, taken].map(|side| side / SCALE);
            let grid = grid(36.75);
            let starts = [true, false]
                .map(|is_centered| grid.row_start(room_in_points, taken_in_points, is_centered))
                .map(|start| (start * SCALE).round());
            assert_eq!(starts, [middle, end], "{taken} of {room} pixels");
        }
    }

    #[test]
    fn whole_pixels_are_found_again_in_points() {
        let grid = grid(36.75);
        for pixels in 0..5_000 {
            let points = grid.to_points(pixels as f32);
            assert_eq!(grid.to_pixels(points), pixels as f32);
            assert!(points <= widen(points) && widen(points) < points + 0.004);
        }
        assert!(widen(f32::MAX).is_finite());
    }
}
