//! The images of a canvas, as large as they are shown. One that was as large in the last drawing is
//! not made again.

use std::sync::Arc;

use aratu_image::resize_part;
use aratu_scene::{Image, Rect};
use aratu_vector::{Bitmap, Item, Texels};

#[derive(Default)]
pub(super) struct Images {
    all: Vec<Resized>,
}

#[derive(PartialEq)]
struct Shown {
    address: usize,
    part: [u32; 4],
    size: [u32; 2],
    window: [u32; 4],
}

struct Resized {
    shown: Shown,
    texels: Arc<Vec<u8>>,
    is_used: bool,
    _kept_at_its_address: Image,
}

impl Images {
    pub(super) fn clear(&mut self) {
        self.all.clear();
    }

    pub(super) fn end(&mut self) {
        self.all
            .retain_mut(|image| std::mem::take(&mut image.is_used));
    }

    // Its edges go to whole pixels, as those of an image in an element do.
    pub(super) fn item(
        &mut self,
        (image, part): (&Image, [u32; 4]),
        to: Rect,
        (scale, view): (f32, [i32; 2]),
    ) -> Option<Item> {
        let pixel = |points: f32| (points * scale).round() as i32;
        let corner = [pixel(to.x), pixel(to.y)];
        let end = [pixel(to.x + to.w), pixel(to.y + to.h)];
        let size = [0, 1].map(|side| end[side].saturating_sub(corner[side]).max(0) as u32);
        let window = window_in(corner, end, view)?;
        let texels = self.texels(
            image,
            Shown {
                address: image.address(),
                part,
                size,
                window,
            },
        )?;
        let [left, top, width, height] = window;
        let at = [
            corner[0] as f32 + left as f32,
            corner[1] as f32 + top as f32,
        ];
        Some(Item::Bitmap(Bitmap {
            at: at.map(|side| side / scale),
            size: [width, height],
            texels: Texels::Colors(texels),
            text: None,
        }))
    }

    fn texels(&mut self, image: &Image, shown: Shown) -> Option<Arc<Vec<u8>>> {
        if let Some(known) = self.all.iter_mut().find(|known| known.shown == shown) {
            known.is_used = true;
            return Some(Arc::clone(&known.texels));
        }
        let Shown {
            part, size, window, ..
        } = shown;
        let texels = resize_part(image, part, size, window)?.own_pixels();
        self.all.push(Resized {
            shown,
            texels: Arc::clone(&texels),
            is_used: true,
            _kept_at_its_address: image.clone(),
        });
        Some(texels)
    }
}

// An image that is no larger than the canvas is made whole, for it may move, and another only where
// it shows.
fn window_in(corner: [i32; 2], end: [i32; 2], view: [i32; 2]) -> Option<[u32; 4]> {
    let first = corner.map(|side| 0_i32.saturating_sub(side).max(0));
    let last = [0, 1].map(|side| end[side].min(view[side]).saturating_sub(corner[side]));
    if (0..2).any(|side| last[side] <= first[side]) {
        return None;
    }
    let size = [0, 1].map(|side| end[side].saturating_sub(corner[side]));
    let (first, last) = if size[0] <= view[0] && size[1] <= view[1] {
        ([0; 2], size)
    } else {
        (first, last)
    };
    let length = [0, 1].map(|side| last[side] - first[side]);
    Some([first[0], first[1], length[0], length[1]].map(|side| side as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: (f32, [i32; 2]) = (2.0, [200, 100]);

    fn texels(images: &mut Images, image: &Image, to: Rect) -> Arc<Vec<u8>> {
        let whole = [0, 0, image.width(), image.height()];
        let item = images.item((image, whole), to, VIEW);
        let Some(Item::Bitmap(Bitmap {
            texels: Texels::Colors(texels),
            ..
        })) = item
        else {
            panic!("an image: {item:?}");
        };
        texels
    }

    fn photo() -> Image {
        Image::new(40, 30, vec![90; 40 * 30 * 4]).expect("an image")
    }

    #[test]
    fn an_image_is_made_once_for_each_size() {
        let (mut images, photo) = (Images::default(), photo());
        let first = texels(&mut images, &photo, Rect::new(0.0, 0.0, 30.0, 30.0));
        images.end();
        let moved = texels(&mut images, &photo, Rect::new(50.0, 9.0, 30.0, 30.0));
        assert!(Arc::ptr_eq(&first, &moved));
        let larger = texels(&mut images, &photo, Rect::new(0.0, 0.0, 40.0, 30.0));
        assert!(!Arc::ptr_eq(&first, &larger));
        images.end();
        assert_eq!(images.all.len(), 2);
        images.end();
        assert!(images.all.is_empty(), "no longer than it is drawn");
    }

    #[test]
    fn an_image_as_large_as_it_shows_is_not_copied() {
        let (mut images, photo) = (Images::default(), photo());
        let texels = texels(&mut images, &photo, Rect::new(3.0, 3.0, 20.0, 15.0));
        assert!(Arc::ptr_eq(&texels, &photo.own_pixels()));
    }
}
