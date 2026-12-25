//! Images at their own size: that of a drawing is in points, and that of any other in its pixels.

use aratu_scene::Image;

use crate::{Error, LARGEST, System, read, svg};

// So that boxes of about the same size share what is decoded.
const LEAST_ROOM: u32 = 64;

/// What the own size of an image depends on: how many pixels the screen has in a point, and how
/// many of the image go in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OwnSize {
    density: u32,
    pixels_per_point: u32,
}

impl Default for OwnSize {
    fn default() -> Self {
        Self::new(1.0, 1.0)
    }
}

impl OwnSize {
    pub fn new(density: f32, pixels_per_point: f32) -> Self {
        let [density, pixels_per_point] = [density, pixels_per_point].map(f32::to_bits);
        Self {
            density,
            pixels_per_point,
        }
    }

    /// Returns how many pixels the screen has in a point.
    pub fn density(&self) -> f32 {
        f32::from_bits(self.density)
    }

    /// Returns how many points an image of some pixels takes.
    pub fn points(&self, pixels: [u32; 2]) -> [f32; 2] {
        let per_point = f32::from_bits(self.pixels_per_point);
        pixels.map(|side| side as f32 / per_point)
    }

    // No more pixels than the screen shows.
    fn size_to_decode(self, width: u32, height: u32) -> (u32, u32) {
        let shown = f64::from(self.density()) / f64::from(f32::from_bits(self.pixels_per_point));
        let part = shown.min(f64::from(LARGEST) / f64::from(width.max(height)));
        if part >= 1.0 {
            return (width, height);
        }
        let side = |length: u32| ((f64::from(length) * part).round() as u32).max(1);
        (side(width), side(height))
    }
}

/// An image at its own size, and only the middle of it, which is what shows in a smaller box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Middle {
    own: OwnSize,
    room: [u32; 2],
}

impl Middle {
    /// Takes the size of the box in points.
    pub fn new(own: OwnSize, room: [f32; 2]) -> Self {
        let around = |side: f32| (side.ceil() as u32).max(LEAST_ROOM).next_power_of_two();
        Self {
            own,
            room: room.map(around),
        }
    }

    /// Returns what is kept of an image, with how many points that takes.
    pub fn of_image(&self, image: Image) -> (Image, [f32; 2]) {
        let points = self.own.points([image.width(), image.height()]);
        self.cut(image, points)
    }

    /// Decodes an image, and returns what is kept of it as `of_image` does.
    pub fn decode(&self, bytes: &[u8], system: Option<System>) -> Result<(Image, [f32; 2]), Error> {
        let (image, points) = if svg::is_svg(bytes) {
            svg::decode_at(bytes, self.own.density())?
        } else {
            let size = |width, height| self.own.size_to_decode(width, height);
            let (image, original) = read(bytes, &size, system)?;
            (image, self.own.points(original))
        };
        Ok(self.cut(image, points))
    }

    fn cut(&self, image: Image, points: [f32; 2]) -> (Image, [f32; 2]) {
        let size = [image.width(), image.height()];
        let kept = [0, 1].map(|side| {
            let share = self.room[side] as f32 / points[side];
            let shown = (share * size[side] as f32).ceil() as u32;
            let is_odd = size[side].wrapping_sub(shown) % 2;
            (shown + is_odd).min(size[side])
        });
        if kept == size {
            return (image, points);
        }
        let share = [0, 1].map(|side| kept[side] as f32 / size[side] as f32);
        let points = [points[0] * share[0], points[1] * share[1]];
        (middle_of(&image, kept), points)
    }
}

fn middle_of(image: &Image, [width, height]: [u32; 2]) -> Image {
    let [left, top] = [
        (image.width() - width) as usize / 2,
        (image.height() - height) as usize / 2,
    ];
    let pixels = image.pixels();
    let rows = pixels.chunks_exact(image.width() as usize * 4);
    let rows = rows.skip(top).take(height as usize);
    let kept = rows.flat_map(|row| &row[left * 4..][..width as usize * 4]);
    let kept: Vec<u8> = kept.copied().collect();
    Image::new(width, height, kept).expect("a part of an image")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_png;

    fn numbered(width: u32, height: u32) -> Image {
        let texels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let texels = texels.flat_map(|(x, y)| [(x / 2) as u8, (y / 2) as u8, 0, 255]);
        Image::new(width, height, texels.collect::<Vec<u8>>()).expect("a valid size")
    }

    fn middle(image: &Image, own: OwnSize, room: [f32; 2]) -> (Image, [f32; 2]) {
        let decoded = Middle::new(own, room).decode(&encode_png(image), None);
        decoded.expect("a PNG")
    }

    #[test]
    fn what_a_box_has_room_for_is_kept_whole() {
        let small = numbered(8, 5);
        let own = OwnSize::new(3.0, 1.0);
        assert_eq!(middle(&small, own, [100.0; 2]), (small, [8.0, 5.0]));
    }

    #[test]
    fn of_a_larger_image_only_the_middle_is_kept() {
        let (image, points) = middle(&numbered(401, 300), OwnSize::default(), [90.0, 30.0]);
        assert_eq!((image.width(), image.height()), (129, 64));
        assert_eq!(
            points,
            [129.0, 64.0],
            "a power of two, and as much on each side"
        );
        assert_eq!(image.pixels()[..4], [136 / 2, 118 / 2, 0, 255]);

        let whole = numbered(401, 300);
        let kept = Middle::new(OwnSize::default(), [90.0, 30.0]).of_image(whole);
        assert_eq!(kept, (image, points));
    }

    #[test]
    fn an_image_with_more_pixels_than_the_screen_has_no_more_than_it() {
        let (image, points) = middle(&numbered(300, 150), OwnSize::new(2.0, 3.0), [100.0; 2]);
        assert_eq!((image.width(), image.height()), (200, 100));
        assert_eq!(points, [100.0, 50.0]);
    }

    #[test]
    fn a_drawing_has_its_size_in_points() {
        const DISC: &[u8] = b"<svg viewBox='0 0 20 10'><circle cx='5' cy='5' r='5'/></svg>";
        let decoded = Middle::new(OwnSize::new(3.0, 7.0), [64.0; 2]).decode(DISC, None);
        let (image, points) = decoded.expect("a drawing");
        assert_eq!((image.width(), image.height()), (60, 30));
        assert_eq!(points, [20.0, 10.0]);
    }

    #[test]
    fn an_image_larger_than_any_gpu_takes_still_has_its_own_size() {
        let system: System = |_, size| {
            let (width, height) = size(8_192, 1_024);
            Image::new(width, height, vec![255; (width * height * 4) as usize])
        };
        let decoded = Middle::new(OwnSize::default(), [64.0; 2]).decode(b"raw", Some(system));
        let (image, points) = decoded.expect("the system's");
        assert_eq!(
            (image.width(), image.height()),
            (32, 32),
            "two pixels to a texel"
        );
        assert_eq!(points, [64.0; 2]);
    }
}
