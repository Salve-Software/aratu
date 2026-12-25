//! The decoded images of a scene.

use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use crate::{QuadStyle, TexelRegion};

/// The pixels of an image in memory that the system's compositor or the GPU reads in place.
pub trait SharedPixels: Any + Send + Sync {
    /// Copies them as `Image::new` takes them.
    fn copy(&self) -> Vec<u8>;

    /// Returns the same pixels with other rows in a region, unless it takes a copy of all of them.
    fn with_rows(
        self: Arc<Self>,
        region: TexelRegion,
        rows: &mut dyn Iterator<Item = &[u8]>,
    ) -> Option<Arc<dyn SharedPixels>> {
        let _ = (region, rows);
        None
    }

    /// Frees what is kept to change them again.
    fn settle(&self) {}
}

#[derive(Clone)]
enum Pixels {
    Own(Arc<Vec<u8>>),
    Shared(Arc<dyn SharedPixels>),
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Own(one), Self::Own(other)) => one == other,
            (Self::Shared(one), Self::Shared(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

impl Eq for Pixels {}

/// RGBA pixels with premultiplied alpha, in rows without padding.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Pixels,
}

impl fmt::Debug for Image {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Image({} x {})", self.width, self.height)
    }
}

impl Image {
    /// Returns `None` when a side is zero or the length does not match the size.
    pub fn new(width: u32, height: u32, pixels: impl Into<Vec<u8>>) -> Option<Self> {
        let pixels = pixels.into();
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && pixels.len() == expected).then_some(Self {
            width,
            height,
            pixels: Pixels::Own(Arc::new(pixels)),
        })
    }

    /// Makes an image of pixels that are elsewhere, for this size.
    pub fn shared(width: u32, height: u32, pixels: Arc<dyn SharedPixels>) -> Self {
        Self {
            width,
            height,
            pixels: Pixels::Shared(pixels),
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Returns the pixels, copied if they are shared with the system.
    pub fn pixels(&self) -> Cow<'_, [u8]> {
        match &self.pixels {
            Pixels::Own(pixels) => Cow::Borrowed(pixels.as_slice()),
            Pixels::Shared(pixels) => Cow::Owned(pixels.copy()),
        }
    }

    /// Iterates over the rows of a region, unless the pixels are shared with the system.
    pub fn rows(&self, region: TexelRegion) -> Option<impl Iterator<Item = &[u8]>> {
        let Pixels::Own(pixels) = &self.pixels else {
            return None;
        };
        let (first, length) = (region.x as usize * 4, region.width as usize * 4);
        let rows = pixels.chunks_exact(self.width as usize * 4);
        let rows = rows.skip(region.y as usize).take(region.height as usize);
        Some(rows.map(move |row| &row[first..first + length]))
    }

    /// Replaces the rows of a region, but not in the copies of this image. Returns whether it
    /// could: not if the region goes past the image, or the system that shares it cannot.
    pub fn write<'a>(
        &mut self,
        region: TexelRegion,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> bool {
        if !region.is_within([self.width, self.height]) {
            return false;
        }
        let pixels = match &mut self.pixels {
            Pixels::Own(pixels) => pixels,
            Pixels::Shared(pixels) => {
                let changed = Arc::clone(pixels).with_rows(region, &mut rows.into_iter());
                let Some(changed) = changed else {
                    return false;
                };
                *pixels = changed;
                return true;
            }
        };
        let (first, length) = (region.x as usize * 4, region.width as usize * 4);
        let kept = Arc::make_mut(pixels).chunks_exact_mut(self.width as usize * 4);
        let kept = kept.skip(region.y as usize).take(region.height as usize);
        for (kept, row) in kept.zip(rows) {
            kept[first..first + length].copy_from_slice(row);
        }
        true
    }

    /// Returns where the pixels are, which images that have the same ones tell alike.
    pub fn address(&self) -> usize {
        match &self.pixels {
            Pixels::Own(pixels) => pixels.as_ptr() as usize,
            Pixels::Shared(pixels) => Arc::as_ptr(pixels).cast::<()>() as usize,
        }
    }

    /// Returns the length of the pixels in bytes.
    pub fn byte_len(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    /// Returns the pixels that are shared with the system, for the backend that put them there.
    pub fn shared_pixels(&self) -> Option<&dyn Any> {
        match &self.pixels {
            Pixels::Own(_) => None,
            Pixels::Shared(pixels) => Some(pixels.as_ref()),
        }
    }
}

/// The id of an image, which stops resolving once the image is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId {
    slot: u32,
    generation: u32,
}

impl ImageId {
    /// Returns the number that `ImageStyle` refers to the image by.
    pub fn slot(self) -> u32 {
        self.slot
    }

    pub(crate) fn generation(self) -> u32 {
        self.generation
    }
}

/// The images of a scene, by slot.
#[derive(Default)]
pub struct Images {
    slots: Vec<Option<Image>>,
    generations: Vec<u32>,
    free: Vec<u32>,
    removals: u64,
    updates: Vec<(u32, TexelRegion)>,
    in_quads: Vec<u32>,
    bytes: usize,
}

impl Images {
    pub fn insert(&mut self, image: Image) -> ImageId {
        self.bytes += image.byte_len();
        let slot = if let Some(slot) = self.free.pop() {
            self.slots[slot as usize] = Some(image);
            slot
        } else {
            self.slots.push(Some(image));
            self.generations.push(0);
            self.slots.len() as u32 - 1
        };
        ImageId {
            slot,
            generation: self.generations[slot as usize],
        }
    }

    pub fn remove(&mut self, id: ImageId) -> Option<Image> {
        self.get(id)?;
        self.updates.retain(|(slot, _)| *slot != id.slot);
        self.in_quads.retain(|slot| *slot != id.slot);
        let slot = id.slot as usize;
        let image = self.slots[slot].take()?;
        self.bytes -= image.byte_len();
        self.generations[slot] = self.generations[slot].wrapping_add(1);
        self.free.push(id.slot);
        self.removals += 1;
        Some(image)
    }

    /// Returns the style of a quad that shows all of an image, stretched into it. The quad takes no
    /// taps, and the image may not be updated.
    pub fn show_in_quads(&mut self, id: ImageId) -> QuadStyle {
        if self.get(id).is_some() && !self.in_quads.contains(&id.slot) {
            self.in_quads.push(id.slot);
        }
        QuadStyle::image(id)
    }

    /// Returns the slots of the images that quads may show.
    pub fn in_quads(&self) -> &[u32] {
        &self.in_quads
    }

    /// Replaces the rows of a region of an image. The backends get only that part again. Returns
    /// whether it could, as `Image::write`.
    pub fn update<'a>(
        &mut self,
        id: ImageId,
        region: TexelRegion,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        let image = self.slots[id.slot as usize].as_mut();
        if !image.is_some_and(|image| image.write(region, rows)) {
            return false;
        }
        let mut updates = self.updates.iter_mut();
        match updates.find(|(slot, _)| *slot == id.slot) {
            Some((_, updated)) => *updated = updated.around(region),
            None => self.updates.push((id.slot, region)),
        }
        true
    }

    /// Frees what is kept to update an image, once it does not change anymore.
    pub fn settle(&self, id: ImageId) {
        if let Some(Pixels::Shared(pixels)) = self.get(id).map(|image| &image.pixels) {
            pixels.settle();
        }
    }

    /// Returns the regions updated since the last call, with the slots of their images.
    pub fn take_updates(&mut self) -> Vec<(u32, TexelRegion)> {
        std::mem::take(&mut self.updates)
    }

    pub(crate) fn is_dirty(&self) -> bool {
        !self.updates.is_empty()
    }

    pub fn get(&self, id: ImageId) -> Option<&Image> {
        if self.generations.get(id.slot as usize) != Some(&id.generation) {
            return None;
        }
        self.slots[id.slot as usize].as_ref()
    }

    /// Returns the image in a slot and its generation.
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

    /// Returns the bytes of pixels held.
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
    fn an_image_keeps_the_memory_it_is_given() {
        let pixels = vec![9; 64 * 64 * 4];
        let place = pixels.as_ptr() as usize;
        let image = Image::new(64, 64, pixels).expect("valid size");
        assert_eq!(image.address(), place);
        assert_eq!(image.clone().address(), place);
    }

    #[test]
    fn pixels_must_be_four_bytes_per_texel() {
        assert!(Image::new(2, 2, vec![0; 16]).is_some());
        assert!(Image::new(2, 2, vec![0; 15]).is_none());
        assert!(Image::new(0, 2, vec![0; 0]).is_none());
    }

    #[test]
    fn an_image_shared_with_the_system_is_as_one_that_is_not() {
        struct Elsewhere;

        impl SharedPixels for Elsewhere {
            fn copy(&self) -> Vec<u8> {
                vec![7; 24]
            }
        }

        let own = Image::new(3, 2, vec![7; 24]).expect("valid size");
        let shared = Image::shared(3, 2, Arc::new(Elsewhere));
        assert_eq!(shared.pixels(), own.pixels());
        assert_eq!(shared.byte_len(), own.byte_len());
        assert_eq!(shared, shared.clone());
        assert!(
            shared
                .shared_pixels()
                .is_some_and(<dyn Any>::is::<Elsewhere>)
        );
        assert!(own.shared_pixels().is_none());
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
    fn an_update_changes_its_region_and_not_the_copies() {
        let mut images = Images::default();
        let id = images.insert(opaque(4, 3));
        let copy = images.get(id).expect("an image").clone();
        let region = |x, y, width, height| TexelRegion {
            x,
            y,
            width,
            height,
        };
        let rows = [&[1; 8][..], &[2; 8][..]];
        assert!(images.update(id, region(1, 1, 2, 2), rows));
        let image = images.get(id).expect("an image");
        let around: Vec<_> = image.rows(region(0, 0, 4, 3)).expect("rows").collect();
        assert_eq!(around[0], [255; 16]);
        assert_eq!(around[1][..4], [255; 4]);
        assert_eq!(around[1][4..12], [1; 8]);
        assert_eq!(around[2][4..], [[2; 4], [2; 4], [255; 4]].concat());
        assert_eq!(copy, opaque(4, 3));

        assert!(images.update(id, region(3, 0, 1, 1), [&[3; 4][..]]));
        assert_eq!(images.take_updates(), [(id.slot(), region(1, 0, 3, 3))]);
        assert!(!images.is_dirty());
    }

    #[test]
    fn an_image_that_is_shared_or_too_small_or_gone_is_not_updated() {
        struct Elsewhere;

        impl SharedPixels for Elsewhere {
            fn copy(&self) -> Vec<u8> {
                vec![7; 16]
            }
        }

        let mut images = Images::default();
        let shared = images.insert(Image::shared(2, 2, Arc::new(Elsewhere)));
        let own = images.insert(opaque(2, 2));
        let texel = TexelRegion::from([1, 1, 1, 1]);
        assert!(!images.update(shared, texel, [&[0; 4][..]]));
        let past = TexelRegion::from([1, 1, 2, 1]);
        assert!(!images.update(own, past, [&[0; 8][..]]));
        assert!(images.update(own, texel, [&[0; 4][..]]));
        images.remove(own);
        assert!(!images.update(own, texel, [&[0; 4][..]]));
        assert!(images.take_updates().is_empty());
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
