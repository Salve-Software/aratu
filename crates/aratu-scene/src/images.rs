//! The decoded images of a scene.

use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use crate::{QuadStyle, TexelRegion};

// A frame that is not drawn leaves the updates of an image for the next one.
const MOST_REGIONS: usize = 8;

/// The pixels of an image in memory that the system's compositor or the GPU reads in place.
pub trait SharedPixels: Any + Send + Sync {
    /// Copies them as `Image::new` takes them.
    fn copy(&self) -> Vec<u8>;

    /// Reads one of them, as `copy` has them.
    fn texel(&self, _at: [u32; 2]) -> Option<[u8; 4]> {
        None
    }

    /// Returns the same pixels with other rows in some regions, one region after the other, unless it
    /// takes a copy of all of them.
    fn with_rows(
        self: Arc<Self>,
        regions: &[TexelRegion],
        rows: &mut dyn Iterator<Item = &[u8]>,
    ) -> Option<Arc<dyn SharedPixels>> {
        let _ = (regions, rows);
        None
    }

    /// Frees what is kept to change them again.
    fn settle(&self) {}

    /// Lets the system have the memory once it is short of it, for pixels that nothing shows now.
    /// Returns whether it does: not while something still reads them, or where no system can.
    fn lend(&self) -> bool {
        false
    }

    /// Takes the memory back after `lend`, and returns whether the pixels are still in it.
    fn take_back(&self) -> bool {
        true
    }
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
#[derive(Clone)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Pixels,
    holders: Option<Arc<()>>,
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.pixels == other.pixels
    }
}

impl Eq for Image {}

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
            holders: Some(Arc::default()),
        })
    }

    /// Makes an image of pixels that are elsewhere, for this size.
    pub fn shared(width: u32, height: u32, pixels: Arc<dyn SharedPixels>) -> Self {
        Self {
            width,
            height,
            pixels: Pixels::Shared(pixels),
            holders: Some(Arc::default()),
        }
    }

    /// Returns a copy for a renderer, which `is_held_elsewhere` does not count.
    pub fn for_renderer(&self) -> Self {
        Self {
            holders: None,
            ..self.clone()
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

    pub(crate) fn texel(&self, [x, y]: [u32; 2]) -> Option<[u8; 4]> {
        match &self.pixels {
            Pixels::Own(pixels) => {
                let at = (y as usize * self.width as usize + x as usize) * 4;
                pixels.get(at..at + 4)?.try_into().ok()
            }
            Pixels::Shared(pixels) => pixels.texel([x, y]),
        }
    }

    /// Returns the pixels to keep them, copied only if they are shared with the system.
    #[doc(hidden)]
    pub fn own_pixels(&self) -> Arc<Vec<u8>> {
        match &self.pixels {
            Pixels::Own(pixels) => Arc::clone(pixels),
            Pixels::Shared(pixels) => Arc::new(pixels.copy()),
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
        self.write_parts(&[region], rows)
    }

    /// Like `write`, for several regions at once, whose rows come one region after the other.
    #[doc(hidden)]
    pub fn write_parts<'a>(
        &mut self,
        regions: &[TexelRegion],
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> bool {
        let size = [self.width, self.height];
        if regions.iter().any(|region| !region.is_within(size)) {
            return false;
        }
        if regions.is_empty() {
            return true;
        }
        let mut rows = rows.into_iter();
        let pixels = match &mut self.pixels {
            Pixels::Own(pixels) => pixels,
            Pixels::Shared(pixels) => {
                let changed = Arc::clone(pixels).with_rows(regions, &mut rows);
                let Some(changed) = changed else {
                    return false;
                };
                *pixels = changed;
                return true;
            }
        };
        let pixels = Arc::make_mut(pixels);
        for region in regions {
            let (first, length) = (region.x as usize * 4, region.width as usize * 4);
            let kept = pixels.chunks_exact_mut(self.width as usize * 4);
            let kept = kept.skip(region.y as usize).take(region.height as usize);
            for (kept, row) in kept.zip(&mut rows) {
                kept[first..first + length].copy_from_slice(row);
            }
        }
        true
    }

    /// Returns whether there is another copy of this image, but for those of renderers.
    pub fn is_held_elsewhere(&self) -> bool {
        let holders = self.holders.as_ref();
        holders.is_some_and(|holders| Arc::strong_count(holders) > 1)
    }

    /// Returns where the pixels are, which images that have the same ones tell alike.
    pub fn address(&self) -> usize {
        match &self.pixels {
            Pixels::Own(pixels) => pixels.as_ptr() as usize,
            Pixels::Shared(pixels) => Arc::as_ptr(pixels).cast::<()>() as usize,
        }
    }

    /// Lets the system have the memory of the pixels, as `SharedPixels::lend` says.
    pub fn lend(&self) -> bool {
        match &self.pixels {
            Pixels::Own(_) => false,
            Pixels::Shared(pixels) => pixels.lend(),
        }
    }

    /// Takes the memory back after `lend`, and returns whether the pixels are still in it.
    pub fn take_back(&self) -> bool {
        match &self.pixels {
            Pixels::Own(_) => true,
            Pixels::Shared(pixels) => pixels.take_back(),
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
        self.update_parts(id, &[region], rows)
    }

    /// Like `update`, for several regions at once, whose rows come one region after the other.
    pub fn update_parts<'a>(
        &mut self,
        id: ImageId,
        regions: &[TexelRegion],
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        let image = self.slots[id.slot as usize].as_mut();
        if !image.is_some_and(|image| image.write_parts(regions, rows)) {
            return false;
        }
        for region in regions {
            self.note_update(id.slot, *region);
        }
        true
    }

    /// Takes the pixels out of an image to change them, or a copy if something else has them too. It
    /// may be without any until `put_pixels`. Returns `None` if they are shared with the system.
    pub fn take_pixels(&mut self, id: ImageId) -> Option<Vec<u8>> {
        self.get(id)?;
        match &mut self.slots[id.slot as usize].as_mut()?.pixels {
            Pixels::Own(pixels) => Some(match Arc::get_mut(pixels) {
                Some(own) => std::mem::take(own),
                None => pixels.to_vec(),
            }),
            Pixels::Shared(_) => None,
        }
    }

    /// Puts back what `take_pixels` took. The backends get the changed regions again. Returns whether
    /// it could: not if there are more or fewer pixels than before.
    pub fn put_pixels(&mut self, id: ImageId, pixels: Vec<u8>, changed: &[TexelRegion]) -> bool {
        let is_as_long = |image: &Image| image.byte_len() == pixels.len();
        if !self.get(id).is_some_and(is_as_long) {
            return false;
        }
        if let Some(image) = &mut self.slots[id.slot as usize] {
            if let Pixels::Own(own) = &mut image.pixels
                && let Some(own) = Arc::get_mut(own)
            {
                *own = pixels;
            } else {
                image.pixels = Pixels::Own(Arc::new(pixels));
            }
        }
        for region in changed {
            self.note_update(id.slot, *region);
        }
        true
    }

    fn note_update(&mut self, slot: u32, region: TexelRegion) {
        let of_image = |(other, _): &&(u32, TexelRegion)| *other == slot;
        let is_full = self.updates.iter().filter(of_image).count() == MOST_REGIONS;
        let mut updated = region;
        while let Some(at) = self
            .updates
            .iter()
            .position(|(other, before)| *other == slot && (is_full || before.is_near(updated)))
        {
            let (_, before) = self.updates.swap_remove(at);
            updated = updated.around(before);
        }
        self.updates.push((slot, updated));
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
    fn a_copy_for_a_renderer_does_not_hold_an_image() {
        let image = opaque(2, 2);
        let drawn = image.for_renderer();
        assert!(!image.is_held_elsewhere() && !drawn.is_held_elsewhere());
        assert_eq!((&drawn, drawn.address()), (&image, image.address()));
        let kept = image.clone();
        assert!(image.is_held_elsewhere() && kept.is_held_elsewhere());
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
    fn pixels_that_are_taken_out_come_back_changed_in_the_same_memory() {
        let mut images = Images::default();
        let id = images.insert(opaque(4, 2));
        let address = images.get(id).expect("an image").address();
        let mut pixels = images.take_pixels(id).expect("its own pixels");
        pixels[..4].fill(7);
        let first = TexelRegion::from([0, 0, 1, 1]);
        assert!(images.put_pixels(id, pixels, &[first]));
        let image = images.get(id).expect("an image").clone();
        assert_eq!(
            (image.address(), &image.pixels()[..5]),
            (address, &[7, 7, 7, 7, 255][..])
        );
        assert_eq!(images.take_updates(), [(id.slot(), first)]);

        let mut pixels = images.take_pixels(id).expect("a copy of them");
        pixels.fill(9);
        assert!(images.put_pixels(id, pixels, &[]));
        assert_eq!(image.pixels()[..4], [7; 4], "another one keeps what it has");
        assert!(!images.put_pixels(id, vec![0; 4], &[]), "too few");
    }

    #[test]
    fn parts_far_apart_are_updated_apart_until_there_are_many() {
        let mut images = Images::default();
        let id = images.insert(opaque(400, 60));
        let region = |x| TexelRegion::from([x, x / 8, 2, 2]);
        let rows = [&[7; 8][..]; 4];
        assert!(images.update_parts(id, &[region(3), region(390)], rows));
        assert!(images.update_parts(id, &[region(4)], rows));
        assert!(images.update_parts(id, &[], rows));
        let joined = TexelRegion::from([3, 0, 3, 2]);
        let updates = [(id.slot(), region(390)), (id.slot(), joined)];
        assert_eq!(images.take_updates(), updates);
        let image = images.get(id).expect("an image");
        let changed = image
            .pixels()
            .chunks_exact(4)
            .filter(|texel| **texel == [7; 4])
            .count();
        assert_eq!(changed, (2 + 3) * 2);
        for at in 0..40 {
            images.update_parts(id, &[region(at * 73 % 390)], rows);
            assert!(images.updates.len() <= MOST_REGIONS);
        }
        let past = [region(3), region(399)];
        assert!(!images.update_parts(id, &past, rows));
    }

    #[test]
    fn an_image_in_the_memory_of_the_system_is_written_once_for_all_its_parts() {
        struct Written(Vec<TexelRegion>);

        impl SharedPixels for Written {
            fn copy(&self) -> Vec<u8> {
                vec![0; 400]
            }

            fn with_rows(
                self: Arc<Self>,
                regions: &[TexelRegion],
                rows: &mut dyn Iterator<Item = &[u8]>,
            ) -> Option<Arc<dyn SharedPixels>> {
                assert_eq!(rows.map(<[u8]>::len).collect::<Vec<_>>(), [8, 8, 12]);
                Some(Arc::new(Self([&self.0[..], regions].concat())))
            }
        }

        let mut images = Images::default();
        let id = images.insert(Image::shared(10, 10, Arc::new(Written(Vec::new()))));
        let regions = [[0, 0, 2, 2], [7, 5, 3, 1]].map(TexelRegion::from);
        let rows = [&[1; 8][..], &[2; 8], &[3; 12]];
        assert!(images.update_parts(id, &regions, rows));
        assert!(images.update_parts(id, &[], [&[4; 8][..]]));
        let pixels = images.get(id).and_then(Image::shared_pixels);
        let written = pixels.and_then(|pixels| pixels.downcast_ref::<Written>());
        assert_eq!(written.expect("the same").0, regions);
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
