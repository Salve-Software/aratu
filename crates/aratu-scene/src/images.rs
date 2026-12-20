//! Decoded images the scene draws, each under an id that stops resolving once it is removed.

use std::sync::Arc;

/// RGBA pixels with premultiplied alpha, one row after the other with no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}

impl Image {
    /// `None` when a side is zero or the pixels are not four bytes per texel.
    pub fn new(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Self> {
        let pixels = pixels.into();
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && pixels.len() == expected).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// An image in the scene. A later image may take its slot; the id then stops resolving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId {
    slot: u32,
    generation: u32,
}

impl ImageId {
    /// What an `ImageStyle` names the image by.
    pub fn slot(self) -> u32 {
        self.slot
    }
}

/// The images instances can show, by slot, and how many have been removed so far: a backend
/// holding a texture per slot looks for stale ones only when that count moves.
#[derive(Default)]
pub struct Images {
    slots: Vec<Option<Image>>,
    generations: Vec<u32>,
    free: Vec<u32>,
    removals: u64,
    bytes: usize,
}

impl Images {
    pub fn insert(&mut self, image: Image) -> ImageId {
        self.bytes += image.pixels.len();
        let slot = match self.free.pop() {
            Some(slot) => {
                self.slots[slot as usize] = Some(image);
                slot
            }
            None => {
                self.slots.push(Some(image));
                self.generations.push(0);
                self.slots.len() as u32 - 1
            }
        };
        ImageId {
            slot,
            generation: self.generations[slot as usize],
        }
    }

    pub fn remove(&mut self, id: ImageId) -> Option<Image> {
        self.get(id)?;
        let slot = id.slot as usize;
        let image = self.slots[slot].take()?;
        self.bytes -= image.pixels.len();
        self.generations[slot] = self.generations[slot].wrapping_add(1);
        self.free.push(id.slot);
        self.removals += 1;
        Some(image)
    }

    pub fn get(&self, id: ImageId) -> Option<&Image> {
        if self.generations.get(id.slot as usize) != Some(&id.generation) {
            return None;
        }
        self.slots[id.slot as usize].as_ref()
    }

    /// The image in `slot` and the generation it belongs to.
    pub fn slot(&self, slot: u32) -> Option<(u32, &Image)> {
        let image = self.slots.get(slot as usize)?.as_ref()?;
        Some((self.generations[slot as usize], image))
    }

    pub fn removals(&self) -> u64 {
        self.removals
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Bytes of pixels held by the images still in the scene.
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque(width: u32, height: u32) -> Image {
        Image::new(width, height, vec![255; (width * height * 4) as usize]).expect("valid size")
    }

    #[test]
    fn pixels_must_be_four_bytes_per_texel() {
        assert!(Image::new(2, 2, vec![0; 16]).is_some());
        assert!(Image::new(2, 2, vec![0; 15]).is_none());
        assert!(Image::new(0, 2, vec![0; 0]).is_none());
    }

    #[test]
    fn a_removed_image_stops_resolving_even_after_its_slot_is_reused() {
        let mut images = Images::default();
        let first = images.insert(opaque(1, 1));
        images.remove(first);
        let second = images.insert(opaque(2, 1));

        assert_eq!(first.slot(), second.slot(), "the slot is reused");
        assert!(images.get(first).is_none());
        assert_eq!(images.get(second).map(Image::width), Some(2));
        assert_eq!(images.remove(first), None);
        assert_eq!(images.removals(), 1);
    }

    #[test]
    fn the_scene_counts_the_bytes_of_the_images_it_holds() {
        let mut images = Images::default();
        let small = images.insert(opaque(2, 2));
        let large = images.insert(opaque(10, 10));
        assert_eq!(images.bytes(), 16 + 400);

        images.remove(large);

        assert_eq!(images.bytes(), 16);
        assert_eq!(images.len(), 1);
        assert!(images.get(small).is_some());
    }

    #[test]
    fn a_slot_names_its_image_and_generation() {
        let mut images = Images::default();
        let id = images.insert(opaque(1, 1));
        images.remove(id);
        let again = images.insert(opaque(3, 3));

        let (generation, image) = images.slot(again.slot()).expect("an image");
        assert_eq!((generation, image.width()), (1, 3));
        assert!(images.slot(7).is_none());
    }
}
