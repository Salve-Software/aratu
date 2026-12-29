//! Reads the images in a file, which are data in base64.

use std::sync::Arc;

use aratu_ui::images::{Size, decode_pixels};

use super::Reading;
use super::moments::number;
use crate::json::Value;
use crate::model::{Level, Picture};

const LONGEST_SIDE: u32 = 2_048;
const MOST_TEXELS: usize = 1 << 24;
const SMALLEST_LEVEL: u32 = 16;

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for letter in text.bytes() {
        let six = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    Some(bytes)
}

fn halved(Level { size, texels }: &Level) -> Level {
    let [width, height] = size.map(|side| side as usize);
    let half = [width.div_ceil(2), height.div_ceil(2)];
    let place = |x: usize, y: usize| (y.min(height - 1) * width + x.min(width - 1)) * 4;
    let mut smaller = Vec::with_capacity(half[0] * half[1] * 4);
    for (x, y) in (0..half[1]).flat_map(|y| (0..half[0]).map(move |x| (2 * x, 2 * y))) {
        let four = [
            place(x, y),
            place(x + 1, y),
            place(x, y + 1),
            place(x + 1, y + 1),
        ];
        smaller.extend((0..4).map(|channel| {
            let sum: u32 = four.iter().map(|at| u32::from(texels[at + channel])).sum();
            ((sum + 2) / 4) as u8
        }));
    }
    Level {
        size: half.map(|side| side as u32),
        texels: Arc::new(smaller),
    }
}

impl<'j> Reading<'j> {
    pub(super) fn picture(&mut self, of: Value<'j>, id: &str) -> Option<Picture> {
        let text = of.get("p").and_then(Value::text).unwrap_or_default();
        let data = text
            .strip_prefix("data:")
            .and_then(|data| data.split_once(";base64,"));
        let Some((_, data)) = data else {
            self.note(&format!("the image “{id}”, which is not in the file"));
            return None;
        };
        let left = MOST_TEXELS.saturating_sub(self.texels_of_pictures);
        let side = left.isqrt().min(LONGEST_SIDE as usize) as u32;
        if side == 0 {
            self.note(&format!("the image “{id}”, as the images are too large"));
            return None;
        }
        let file = from_base64(data);
        let image = file.and_then(|file| decode_pixels(&file, Size::Within(side, side)).ok());
        let Some(image) = image else {
            self.note(&format!("the image “{id}”, which cannot be decoded"));
            return None;
        };
        let own = [image.width(), image.height()];
        self.texels_of_pictures += own[0] as usize * own[1] as usize;
        let whole = Level {
            size: own,
            texels: image.own_pixels(),
        };
        let levels = std::iter::successors(Some(whole), |level| {
            let is_small = level.size.iter().all(|side| *side <= SMALLEST_LEVEL);
            (!is_small).then(|| halved(level))
        });
        let own = own.map(|side| side as f32);
        let side = |name: &str, own: f32| {
            let side = of.get(name).and_then(number);
            side.filter(|side| *side > 0.0).unwrap_or(own)
        };
        Some(Picture {
            size: [side("w", own[0]), side("h", own[1])],
            levels: levels.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_become_bytes() {
        assert_eq!(from_base64("dGlkZXM=").as_deref(), Some(&b"tides"[..]));
        assert_eq!(from_base64("dGlk\nZQ==").as_deref(), Some(&b"tide"[..]));
        assert_eq!(from_base64("ti*e"), None);
    }
}
