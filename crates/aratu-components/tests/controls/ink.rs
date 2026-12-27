//! What is on the screen, found by its color.

use std::collections::HashMap;

use aratu_ui::Headless;

const PIXELS: f32 = 3.0;

pub(crate) type Pixel = [u8; 4];

// The box around the pixels that `is_ink` takes, in a part of the screen. All in points.
pub(crate) fn bounds(
    app: &mut Headless,
    [x, y, width, height]: [f32; 4],
    is_ink: impl Fn(Pixel) -> bool,
) -> Option<[f32; 4]> {
    let picture = app.picture();
    let (across, down) = (picture.width() as usize, picture.height() as usize);
    let pixels = picture.pixels();
    let span = |from: f32, long: f32, most: usize| {
        let start = (from * PIXELS).round().max(0.0) as usize;
        let end = ((from + long) * PIXELS).round().max(0.0) as usize;
        start.min(most)..end.min(most)
    };
    let mut found: Option<[usize; 4]> = None;
    for row in span(y, height, down) {
        for column in span(x, width, across) {
            let at = (row * across + column) * 4;
            let pixel = pixels[at..at + 4].try_into().expect("four bytes");
            if is_ink(pixel) {
                let [left, top, right, bottom] = found.unwrap_or([column, row, column, row]);
                found = Some([
                    left.min(column),
                    top.min(row),
                    right.max(column),
                    bottom.max(row),
                ]);
            }
        }
    }
    let [left, top, right, bottom] = found?.map(|side| side as f32 / PIXELS);
    let one = 1.0 / PIXELS;
    Some([left, top, right - left + one, bottom - top + one])
}

// Every pixel of a part of the screen, from one picture of it.
pub(crate) fn pixels(app: &mut Headless, part: [f32; 4]) -> Vec<Pixel> {
    let picture = app.picture();
    let part = part.map(|side| (side * PIXELS).round() as u32);
    let part = aratu_ui::images::crop(&picture, part).expect("a part of the screen");
    let pixels = part.pixels();
    let pixels = pixels.chunks_exact(4);
    pixels
        .map(|pixel| pixel.try_into().expect("four bytes"))
        .collect()
}

pub(crate) fn contrast(app: &mut Headless, part: [f32; 4]) -> f32 {
    let pixels = pixels(app, part);
    let mut counts: HashMap<Pixel, u32> = HashMap::new();
    for pixel in &pixels {
        *counts.entry(*pixel).or_default() += 1;
    }
    let most_common = counts.iter().max_by_key(|(_, count)| **count);
    let ground = luminance(*most_common.expect("a part of the screen").0);
    let apart = pixels.iter().map(|pixel| {
        let ink = luminance(*pixel);
        (ink.max(ground) + 0.05) / (ink.min(ground) + 0.05)
    });
    apart.fold(1.0, f32::max)
}

pub(crate) fn luminance([red, green, blue, _]: Pixel) -> f32 {
    let linear = [red, green, blue].map(|channel| {
        let part = f32::from(channel) / 255.0;
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

pub(crate) fn pixel_at(app: &mut Headless, [x, y]: [f32; 2]) -> Pixel {
    let picture = app.picture();
    let [column, row] = [x, y].map(|place| (place * PIXELS) as usize);
    let at = (row * picture.width() as usize + column) * 4;
    picture.pixels()[at..at + 4].try_into().expect("four bytes")
}

pub(crate) fn middle([x, y, width, height]: [f32; 4]) -> [f32; 2] {
    [x + width / 2.0, y + height / 2.0]
}

pub(crate) fn frame(app: &Headless, label: &str) -> [f32; 4] {
    let found = app.find(label);
    found
        .unwrap_or_else(|| panic!("no {label:?} among {:?}", app.read()))
        .frame
}

pub(crate) fn is_white(pixel: Pixel) -> bool {
    pixel[..3].iter().all(|channel| *channel > 250)
}
