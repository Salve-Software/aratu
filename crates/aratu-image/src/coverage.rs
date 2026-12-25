//! How much of each pixel of a box an image covers, which is all it takes to show it in one color.

use aratu_scene::{Image, Radii};

use crate::{Error, OwnSize, PNG, Size, System, read, svg};

// What takes no longer than laying out a line of text.
const QUICK_TEXT: usize = 16 << 10;
const QUICK_PIXELS: u64 = 1 << 16;

/// How an image is fitted to its box: cropped, letterboxed, stretched, or at its own size in the
/// middle and cropped where it is larger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Fill,
    Center,
}

/// The box that an image is shown in, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    room: [u32; 2],
    fit: Fit,
    own: OwnSize,
    radii: Radii,
}

/// Where an image goes in what shows of it: how many pixels there are, and the two corners that all
/// of the image is between, which may be past them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub size: [u32; 2],
    pub ends: [[f32; 2]; 2],
}

/// How much of each pixel is covered, in rows from the top, and how large the image was in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    pub size: [u32; 2],
    pub texels: Vec<u8>,
    pub image_size: [f32; 2],
}

impl Frame {
    pub fn new(room: [f32; 2], fit: Fit) -> Self {
        Self {
            room: room.map(whole),
            fit,
            own: OwnSize::default(),
            radii: Radii::NONE,
        }
    }

    /// Tells how large an image is with `Fit::Center`.
    pub fn with_own_size(self, own: OwnSize) -> Self {
        Self { own, ..self }
    }

    /// Rounds the corners of what shows of the image.
    pub fn rounded(self, radii: Radii) -> Self {
        Self { radii, ..self }
    }

    /// Returns where an image goes. Its size is in points for `Fit::Center`, and otherwise in what
    /// it is in.
    pub fn spot_of(&self, image: [f32; 2]) -> Spot {
        let room = self.room.map(|side| side as f32);
        let shares = [room[0] / image[0], room[1] / image[1]];
        match self.fit {
            Fit::Fill => Spot {
                size: self.room,
                ends: [[0.0; 2], room],
            },
            Fit::Contain => {
                let by = shares[0].min(shares[1]);
                let size = image.map(|side| whole(side * by));
                let end = size.map(|side| side as f32);
                Spot {
                    size,
                    ends: [[0.0; 2], end],
                }
            }
            Fit::Cover => {
                let by = shares[0].max(shares[1]);
                let past = [0, 1].map(|side| (image[side] * by - room[side]) / 2.0);
                let start = past.map(|past| -past);
                let end = [0, 1].map(|side| room[side] + past[side]);
                Spot {
                    size: self.room,
                    ends: [start, end],
                }
            }
            Fit::Center => {
                let own = image.map(|side| side * self.own.density());
                let size = [0, 1].map(|side| whole(own[side]).min(self.room[side]));
                let start = [0, 1].map(|side| (size[side] as f32 - own[side]) / 2.0);
                Spot {
                    size,
                    ends: [start, [start[0] + own[0], start[1] + own[1]]],
                }
            }
        }
    }

    fn size_to_decode(&self) -> Size {
        let [across, down] = self.room;
        match self.fit {
            Fit::Contain => Size::Within(across, down),
            Fit::Cover | Fit::Fill => Size::Covering(across, down),
            Fit::Center => Size::Whole,
        }
    }

    /// Returns how many pixels a point has, with `Fit::Center`.
    pub fn density_at_own_size(&self) -> Option<f32> {
        (self.fit == Fit::Center).then(|| self.own.density())
    }

    /// Returns the longest side of the box.
    pub fn longest_side(&self) -> u32 {
        self.room[0].max(self.room[1])
    }

    /// Returns what an image of a size covers, given a function that draws it where it goes.
    pub fn coverage(&self, image_size: [f32; 2], cover: impl FnOnce(&Spot) -> Vec<u8>) -> Coverage {
        let spot = self.spot_of(image_size);
        let mut texels = cover(&spot);
        self.round(spot.size, &mut texels);
        Coverage {
            size: spot.size,
            texels,
            image_size,
        }
    }

    fn round(&self, size: [u32; 2], texels: &mut [u8]) {
        let around = if self.fit == Fit::Center {
            self.room
        } else {
            size
        };
        let inset = [0, 1].map(|side| (around[side] - size[side]) as f32 / 2.0);
        let radii = self.radii.within(around.map(|side| side as f32));
        let [width, height] = size;
        for (corner, radius) in radii.into_iter().enumerate() {
            let (is_right, is_bottom) = (corner % 2 == 1, corner >= 2);
            let into = inset.map(|inset| radius - inset);
            let reach = [0, 1].map(|side| (into[side].ceil().max(0.0) as u32).min(size[side]));
            for (y, x) in (0..reach[1]).flat_map(|y| (0..reach[0]).map(move |x| (y, x))) {
                let away = [into[0] - x as f32 - 0.5, into[1] - y as f32 - 0.5];
                let kept = (radius + 0.5 - away[0].hypot(away[1])).clamp(0.0, 1.0);
                let column = if is_right { width - 1 - x } else { x };
                let row = if is_bottom { height - 1 - y } else { y };
                let texel = &mut texels[(row * width + column) as usize];
                *texel = (f32::from(*texel) * kept + 0.5) as u8;
            }
        }
    }
}

impl Coverage {
    /// Returns how much of each pixel an image covers, by its alpha.
    pub fn of_image(image: &Image, frame: &Frame) -> Self {
        Self::of_points(image, None, frame)
    }

    pub(crate) fn of_points(image: &Image, points: Option<[f32; 2]>, frame: &Frame) -> Self {
        let size = [image.width(), image.height()];
        let points = points.unwrap_or_else(|| frame.own.points(size));
        let alphas = alphas_of(image);
        frame.coverage(points, |spot| resample(&alphas, size, spot))
    }

    pub(crate) fn of_all(image: &Image) -> Self {
        let size = [image.width(), image.height()];
        Self {
            size,
            texels: alphas_of(image),
            image_size: size.map(|side| side as f32),
        }
    }
}

fn alphas_of(image: &Image) -> Vec<u8> {
    let pixels = image.pixels();
    pixels.chunks_exact(4).map(|texel| texel[3]).collect()
}

/// Decodes an image that is shown in one color.
pub fn cover(bytes: &[u8], frame: &Frame, system: Option<System>) -> Result<Coverage, Error> {
    if svg::is_svg(bytes) {
        return svg::cover(bytes, frame);
    }
    let size = if bytes.starts_with(PNG) {
        Size::Whole
    } else {
        frame.size_to_decode()
    };
    let size = |width, height| size.of(width, height);
    let (image, original) = read(bytes, &size, system)?;
    let points = frame.own.points(original);
    Ok(Coverage::of_points(&image, Some(points), frame))
}

/// Returns whether `cover` takes less than sending an image to another thread is worth.
pub fn is_quick_to_cover(bytes: &[u8]) -> bool {
    if svg::is_svg(bytes) {
        return bytes.len() <= QUICK_TEXT;
    }
    let side = |at: usize| {
        let side = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u64::from(u32::from_be_bytes(side)))
    };
    let pixels = side(16).zip(side(20)).map(|(width, height)| width * height);
    bytes.starts_with(PNG) && pixels.is_some_and(|pixels| pixels <= QUICK_PIXELS)
}

fn whole(side: f32) -> u32 {
    (side.round() as u32).max(1)
}

// The texels that show in each pixel along a side, and how much of the pixel each of them is.
struct Shares {
    first: Vec<usize>,
    ends: Vec<usize>,
    all: Vec<f32>,
}

impl Shares {
    fn new(texels: u32, [low, high]: [f32; 2], pixels: u32) -> Self {
        let (texels, last) = (texels as f32, texels as usize - 1);
        let step = texels / (high - low);
        let mut shares = Self {
            first: Vec::with_capacity(pixels as usize),
            ends: Vec::with_capacity(pixels as usize),
            all: Vec::new(),
        };
        for pixel in 0..pixels {
            let start = (pixel as f32 - low) * step;
            if step > 1.0 {
                let (start, end) = (start.max(0.0), (start + step).min(texels));
                let first = (start as usize).min(last);
                let past = (end.ceil() as usize).clamp(first + 1, last + 1);
                let share = |texel: usize| {
                    let inside = end.min(texel as f32 + 1.0) - start.max(texel as f32);
                    inside.max(0.0) / (end - start)
                };
                shares.first.push(first);
                shares.all.extend((first..past).map(share));
            } else {
                let from = (start + step / 2.0 - 0.5).clamp(0.0, last as f32);
                let (first, part) = (from as usize, from.fract());
                shares.first.push(first);
                shares.all.push(1.0 - part);
                shares.all.extend((first < last).then_some(part));
            }
            shares.ends.push(shares.all.len());
        }
        shares
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &[f32])> {
        let starts = [0].into_iter().chain(self.ends.iter().copied());
        let parts = starts
            .zip(&self.ends)
            .map(|(start, end)| &self.all[start..*end]);
        self.first.iter().copied().zip(parts)
    }
}

fn resample(alphas: &[u8], [width, height]: [u32; 2], spot: &Spot) -> Vec<u8> {
    let [low, high] = spot.ends;
    if spot.size == [width, height] && low == [0.0; 2] {
        return alphas.to_vec();
    }
    let across = Shares::new(width, [low[0], high[0]], spot.size[0]);
    let down = Shares::new(height, [low[1], high[1]], spot.size[1]);
    let rows: Vec<&[u8]> = alphas.chunks_exact(width as usize).collect();
    let mut sums = vec![0.0; width as usize];
    let mut texels = Vec::with_capacity(spot.size[0] as usize * spot.size[1] as usize);
    for (first, parts) in down.iter() {
        sums.fill(0.0);
        for (row, part) in rows[first..].iter().zip(parts) {
            for (sum, alpha) in sums.iter_mut().zip(*row) {
                *sum += f32::from(*alpha) * part;
            }
        }
        texels.extend(across.iter().map(|(first, parts)| {
            let row = sums[first..].iter().zip(parts);
            (row.map(|(sum, part)| sum * part).sum::<f32>() + 0.5) as u8
        }));
    }
    texels
}

#[cfg(test)]
mod tests {
    use aratu_scene::Corners;

    use super::*;
    use crate::{decode, encode_png};

    fn image(width: u32, height: u32, alpha: impl Fn(u32, u32) -> u8) -> Image {
        let texels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let texels = texels.flat_map(|(x, y)| [0, 0, 0, alpha(x, y)]);
        Image::new(width, height, texels.collect::<Vec<u8>>()).expect("a valid size")
    }

    fn covered(image: &Image, room: [f32; 2], fit: Fit) -> Coverage {
        Coverage::of_image(image, &Frame::new(room, fit))
    }

    #[test]
    fn an_image_as_large_as_its_box_keeps_each_alpha() {
        let slope = image(8, 4, |x, y| (x * 30 + y) as u8);
        for fit in [Fit::Cover, Fit::Contain, Fit::Fill, Fit::Center] {
            let same = covered(&slope, [8.0, 4.0], fit);
            assert_eq!((same.size, same.image_size), ([8, 4], [8.0, 4.0]));
            let alphas = slope.pixels();
            let alphas = alphas.chunks_exact(4).map(|texel| texel[3]);
            assert!(same.texels.into_iter().eq(alphas));
        }
    }

    #[test]
    fn a_wide_image_is_cut_letterboxed_or_stretched() {
        let halves = image(8, 4, |x, _| if x < 4 { 0 } else { 255 });
        let cut = covered(&halves, [4.0, 4.0], Fit::Cover);
        assert_eq!(
            (cut.size, &cut.texels[..4]),
            ([4, 4], &[0, 0, 255, 255][..])
        );
        let whole = covered(&halves, [4.0, 4.0], Fit::Contain);
        assert_eq!(
            (whole.size, &whole.texels[..4]),
            ([4, 2], &[0, 0, 255, 255][..])
        );
        let taller = covered(&halves, [4.0, 4.0], Fit::Fill);
        assert_eq!(
            (taller.size, taller.texels),
            ([4, 4], [0, 0, 255, 255].repeat(4))
        );
    }

    #[test]
    fn an_image_at_its_own_size_is_in_the_middle_and_cut_where_it_is_larger() {
        let steps = image(6, 2, |x, y| (x * 40 + y) as u8);
        let small = covered(&steps, [10.0, 7.0], Fit::Center);
        assert_eq!((small.size, small.image_size), ([6, 2], [6.0, 2.0]));
        assert_eq!(small.texels[..6], [0, 40, 80, 120, 160, 200]);
        let cut = covered(&steps, [2.0, 7.0], Fit::Center);
        assert_eq!(
            (cut.size, &cut.texels[..]),
            ([2, 2], &[80, 120, 81, 121][..])
        );

        let dense = |density: f32, pixels_per_point: f32| {
            let own = OwnSize::new(density, pixels_per_point);
            let frame = Frame::new([30.0; 2], Fit::Center).with_own_size(own);
            let Coverage {
                size, image_size, ..
            } = Coverage::of_image(&steps, &frame);
            (size, image_size)
        };
        assert_eq!(dense(3.0, 1.0), ([18, 6], [6.0, 2.0]), "of points");
        assert_eq!(dense(3.0, 2.0), ([9, 3], [3.0, 1.0]));
        assert_eq!(dense(1.0, 2.0), ([3, 1], [3.0, 1.0]));
    }

    #[test]
    fn what_is_in_the_middle_of_a_box_is_only_cut_by_the_corners_it_reaches() {
        let cut = |side: u32, radius: f32| {
            let all = image(side, side, |_, _| 255);
            let frame = Frame::new([16.0; 2], Fit::Center).rounded(Radii::all(radius));
            let texels = Coverage::of_image(&all, &frame).texels;
            let same = covered(&all, [16.0; 2], Fit::Center).texels;
            texels
                .iter()
                .zip(&same)
                .filter(|(one, other)| one != other)
                .count()
        };
        assert_eq!([cut(8, 8.0), cut(12, 4.0)], [0, 0]);
        assert_eq!(cut(14, 8.0) % 4, 0);
        assert!(0 < cut(14, 8.0) && cut(14, 8.0) < cut(16, 8.0));
    }

    #[test]
    fn a_smaller_image_is_smooth_in_a_larger_box() {
        let halves = image(2, 1, |x, _| if x == 0 { 0 } else { 200 });
        let larger = covered(&halves, [8.0, 4.0], Fit::Cover);
        assert_eq!(larger.texels[..8], [0, 0, 25, 75, 125, 175, 200, 200]);
    }

    #[test]
    fn what_covers_all_covers_all_at_any_size() {
        let (one, many) = (image(1, 1, |_, _| 255), image(61, 47, |_, _| 255));
        for room in [[1.0, 1.0], [7.0, 3.0], [61.0, 46.0], [100.0, 90.0]] {
            for fit in [Fit::Cover, Fit::Contain, Fit::Fill] {
                for image in [&one, &many] {
                    let Coverage { size, texels, .. } = covered(image, room, fit);
                    assert_eq!(texels, vec![255; (size[0] * size[1]) as usize]);
                }
            }
        }
    }

    #[test]
    fn a_radius_cuts_the_corners_that_it_is_for() {
        let all = image(1, 1, |_, _| 255);
        let frame = Frame::new([16.0; 2], Fit::Cover).rounded(Radii::all(4.0).only(Corners::TOP));
        let Coverage { texels, .. } = Coverage::of_image(&all, &frame);
        let at = |x: usize, y: usize| texels[y * 16 + x];
        assert_eq!([at(0, 0), at(15, 0)], [0; 2]);
        assert_eq!([at(8, 0), at(8, 8), at(0, 15), at(15, 15)], [255; 4]);
        assert!((1..255).contains(&at(1, 1)), "{}", at(1, 1));
    }

    #[test]
    fn a_file_covers_as_much_as_it_would_paint() {
        const DISC: &[u8] = b"<svg viewBox='0 0 4 4'><circle cx='2' cy='2' r='2'/></svg>";
        let frame = Frame::new([32.0, 48.0], Fit::Contain);
        let drawn = cover(DISC, &frame, None).expect("a drawing");
        assert_eq!((drawn.size, drawn.image_size), ([32, 32], [4.0, 4.0]));
        let painted = decode(DISC, Size::Within(32, 48), None).expect("a drawing");
        let painted = Coverage::of_image(&painted, &frame);
        let mut pairs = drawn.texels.iter().zip(&painted.texels);
        assert!(pairs.all(|(one, other)| one.abs_diff(*other) <= 1));
        let file = encode_png(&image(8, 4, |x, _| if x < 4 { 0 } else { 255 }));
        let read = cover(&file, &Frame::new([4.0, 4.0], Fit::Cover), None);
        assert_eq!(read.expect("a PNG").texels[..4], [0, 0, 255, 255]);
        assert!(cover(b"nothing", &frame, None).is_err());
    }

    #[test]
    fn small_files_are_quick_and_photos_are_not() {
        let small = encode_png(&image(200, 200, |_, _| 9));
        let large = encode_png(&image(300, 300, |_, _| 9));
        assert!(is_quick_to_cover(&small) && !is_quick_to_cover(&large));
        assert!(is_quick_to_cover(b"<svg/>"));
        let long = "<svg/>".to_owned() + &" ".repeat(20_000);
        assert!(!is_quick_to_cover(long.as_bytes()));
        assert!(!is_quick_to_cover(b"\xff\xd8\xff"), "a JPEG");
        assert!(!is_quick_to_cover(PNG), "cut short");
    }
}
