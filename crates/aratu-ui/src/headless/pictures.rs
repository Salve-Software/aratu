//! What an app without a window looks like, and whether it still does.

use std::path::Path;
use std::{env, fs, io};

use aratu_image::{Size, decode, encode_png};
use aratu_raster::Bitmap;
use aratu_render::Viewport;
use aratu_scene::{Image, LayerId, QuadId, Rgba};

use super::Headless;
use crate::clock;
use crate::host::environment::window_color;
use crate::host::native_views::tints_of_materials;

const WRITE_PICTURES: &str = "ARATU_WRITE_PICTURES";
// Edges are computed in floating point, which not every processor rounds alike.
const SLACK: u8 = 2;

impl Headless {
    /// Returns what is on the screen, drawn by the processor. Native views are not in it, of a
    /// material there is only its tint, and for the keyboard of a phone there are plain keys.
    pub fn picture(&mut self) -> Image {
        self.flush();
        self.picture_as_it_is()
    }

    pub(super) fn picture_as_it_is(&mut self) -> Image {
        let (width, height, scale) = self.size;
        let [width, height] = [width, height].map(|side| (side * scale).round() as u32);
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        let mut bitmap = Bitmap::new(width, height);
        let now = clock::now();
        let tints = tints_of_materials();
        self.fill_boxes(tints.iter().copied());
        self.raster.sync_at(&mut self.scene, viewport, now);
        self.raster.draw_at(&mut bitmap, window_color(), now);
        let clear = |(layer, quad, _)| (layer, quad, Rgba::TRANSPARENT);
        self.fill_boxes(tints.into_iter().map(clear));
        let pixels = self.draw_phone(bitmap.as_bytes().to_vec());
        Image::new(width, height, pixels).expect("a screen with a size")
    }

    // Not in the scene of a window: its box is under the glass, which would be colored twice.
    fn fill_boxes(&mut self, boxes: impl Iterator<Item = (LayerId, QuadId, Rgba)>) {
        for (layer, quad, fill) in boxes {
            let quads = &mut self.scene[layer].quads;
            if let Some(mut style) = quads.style(quad) {
                style.fill = fill;
                quads.set_style(quad, style);
            }
        }
    }

    /// Writes what is on the screen to a PNG file, and makes its folder.
    pub fn save_picture(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        write_picture(path.as_ref(), &self.picture())
    }

    /// Panics unless the screen looks as in a PNG file. With `ARATU_WRITE_PICTURES=1` in the
    /// environment, it writes the file instead.
    #[track_caller]
    pub fn assert_looks_like(&mut self, path: impl AsRef<Path>) {
        let (shown, path) = (self.picture(), path.as_ref());
        let result = if env::var_os(WRITE_PICTURES).is_some_and(|value| value == "1") {
            write_picture(path, &shown).map_err(|error| error.to_string())
        } else {
            compare_with_file(path, &shown)
        };
        if let Err(problem) = result {
            panic!("{}: {problem}", path.display());
        }
    }
}

pub(super) fn write_picture(path: &Path, shown: &Image) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(path, encode_png(shown))
}

fn compare_with_file(path: &Path, shown: &Image) -> Result<(), String> {
    let file = fs::read(path)
        .map_err(|error| format!("{error}; {WRITE_PICTURES}=1 in the environment writes it"))?;
    let expected = decode(&file, Size::Whole, None).map_err(|error| error.to_string())?;
    let new = path.with_extension("new.png");
    let Some(difference) = difference(&expected, shown) else {
        let _ = fs::remove_file(new);
        return Ok(());
    };
    write_picture(&new, shown).map_err(|error| error.to_string())?;
    Err(format!(
        "{difference}; the screen is in {}, and {WRITE_PICTURES}=1 in the environment accepts it",
        new.display()
    ))
}

fn difference(expected: &Image, shown: &Image) -> Option<String> {
    let (width, height) = (expected.width(), expected.height());
    if (width, height) != (shown.width(), shown.height()) {
        let (now_wide, now_tall) = (shown.width(), shown.height());
        return Some(format!(
            "it has {width} × {height} pixels, and the screen {now_wide} × {now_tall}"
        ));
    }
    let pixels = [expected.pixels(), shown.pixels()];
    let [expected, shown] = pixels.each_ref().map(|pixels| pixels.chunks_exact(4));
    let is_other = |one: &[u8], other: &[u8]| {
        let mut channels = one.iter().zip(other);
        channels.any(|(one, other)| one.abs_diff(*other) > SLACK)
    };
    let places = (0..height).flat_map(|y| (0..width).map(move |x| [x, y]));
    let pixels = places.zip(expected.zip(shown));
    let other = pixels.filter(|(_, (expected, shown))| is_other(expected, shown));
    let (mut count, mut first, mut last) = (0, [u32::MAX; 2], [0; 2]);
    for (place, _) in other {
        count += 1;
        for axis in 0..2 {
            first[axis] = first[axis].min(place[axis]);
            last[axis] = last[axis].max(place[axis]);
        }
    }
    (count > 0).then(|| format!("{count} pixels are other, between {first:?} and {last:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Appearance, Material, column, light_dark, row, scroll, signal, text};

    const RED: Rgba = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba = Rgba([0, 0, 255, 255]);

    fn pixel(image: &Image, [x, y]: [u32; 2]) -> [u8; 4] {
        let at = (y * image.width() + x) as usize * 4;
        image.pixels()[at..at + 4].try_into().expect("four bytes")
    }

    #[test]
    fn a_picture_has_every_pixel_of_the_screen() {
        let half = || row().size(20.0, 30.0).background(RED);
        let mut app = Headless::new(40.0, 30.0, 2.0, half);
        let picture = app.picture();
        assert_eq!((picture.width(), picture.height()), (80, 60));
        assert_eq!(pixel(&picture, [39, 59]), RED.0);
        assert_eq!(pixel(&picture, [40, 59]), Rgba::WHITE.0);
    }

    #[test]
    fn a_picture_is_of_the_time_of_the_app() {
        let mut app = Headless::new(40.0, 100.0, 1.0, || {
            let page = scroll().fill().scroll_indicator(RED);
            page.child(row().height(400.0).shrink(0.0))
        });
        let on_the_thumb = [36, 12];
        assert_eq!(pixel(&app.picture(), on_the_thumb), RED.0);
        app.advance(5.0);
        assert_eq!(pixel(&app.picture(), on_the_thumb), Rgba::WHITE.0);
    }

    #[test]
    fn a_picture_shows_what_changed_since_the_last() {
        let is_on = signal(false);
        let color = move || if is_on.get() { BLUE } else { RED };
        let mut app = Headless::new(40.0, 30.0, 1.0, move || {
            row()
                .fill()
                .background(color)
                .on_tap(move || is_on.set(true))
        });
        assert_eq!(pixel(&app.picture(), [20, 15]), RED.0);
        app.tap_at(20.0, 15.0);
        assert_eq!(pixel(&app.picture(), [20, 15]), BLUE.0);
    }

    #[test]
    fn the_same_app_in_the_dark_has_other_colors() {
        let mut app = Headless::new(40.0, 30.0, 1.0, || {
            row().size(20.0, 30.0).background(light_dark(RED, BLUE))
        });
        app.set_background(Rgba::BLACK);
        app.set_appearance(Appearance::Dark);
        let picture = app.picture();
        assert_eq!(pixel(&picture, [5, 5]), BLUE.0);
        assert_eq!(pixel(&picture, [35, 5]), Rgba::BLACK.0);
    }

    #[test]
    fn letters_are_in_the_picture() {
        let mut app = Headless::new(100.0, 40.0, 2.0, || column().child(text("Aratu")));
        let picture = app.picture();
        let dark = |texel: &&[u8]| texel[0] < 128;
        assert!(picture.pixels().chunks_exact(4).filter(dark).count() > 50);
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_picture_has_the_tint_of_a_material_and_what_is_around_it() {
        let half = Rgba([255, 0, 0, 128]);
        let tint = signal(RED);
        let mut app = Headless::new(40.0, 30.0, 1.0, move || {
            let glass = move || Material::GLASS.tint(tint.get());
            let badge = row().size(4.0, 4.0).background(Rgba::WHITE);
            let bar = row().size(20.0, 30.0).material(glass).child(badge);
            row().fill().background(BLUE).child(bar)
        });
        let seen = |app: &mut Headless| {
            let picture = app.picture();
            [[2, 2], [10, 15], [30, 15]].map(|at| pixel(&picture, at))
        };
        let expected = [Rgba::WHITE, RED, BLUE].map(|Rgba(color)| color);
        assert_eq!(seen(&mut app), expected);
        assert_eq!(seen(&mut app), expected, "once more");
        tint.set(half);
        app.settle();
        assert_eq!(seen(&mut app)[1], half.over(BLUE).0);
        tint.set(Rgba::TRANSPARENT);
        app.settle();
        assert_eq!(seen(&mut app)[1], BLUE.0);
    }

    #[test]
    fn a_screen_that_changed_is_told_and_kept_beside_the_file() {
        let folder = env::temp_dir().join(format!("aratu-pictures-{}", std::process::id()));
        let file = folder.join("home.png");
        let new = folder.join("home.new.png");
        let color = signal(RED);
        let mut app = Headless::new(40.0, 30.0, 1.0, move || {
            let corner = row().size(4.0, 3.0).background(move || color.get());
            column().padding(10.0).child(corner)
        });
        let missing = compare_with_file(&file, &app.picture());
        assert!(missing.is_err_and(|told| told.contains(WRITE_PICTURES)));

        write_picture(&file, &app.picture()).expect("a file");
        assert_eq!(compare_with_file(&file, &app.picture()), Ok(()));

        color.set(BLUE);
        let told = compare_with_file(&file, &app.picture()).expect_err("a change");
        let expected = "12 pixels are other, between [10, 10] and [13, 12]";
        assert!(told.starts_with(expected), "{told}");
        let kept = fs::read(&new).expect("the new picture");
        let kept = decode(&kept, Size::Whole, None).expect("a PNG");
        assert_eq!(kept, app.picture());

        color.set(RED);
        assert_eq!(compare_with_file(&file, &app.picture()), Ok(()));
        assert!(!new.exists(), "it is of a problem that is gone");
        fs::remove_dir_all(folder).expect("the files of this test");
    }

    #[test]
    fn a_picture_of_another_size_is_not_compared() {
        let [mut small, mut large] = [10.0, 20.0].map(|width| Headless::new(width, 10.0, 1.0, row));
        let told = difference(&small.picture(), &large.picture());
        let expected = "it has 10 × 10 pixels, and the screen 20 × 10";
        assert_eq!(told.as_deref(), Some(expected));
    }
}
