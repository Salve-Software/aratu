//! Surfaces whose texels the CPU reads or writes in place.

use std::ptr::NonNull;

use aratu_scene::TexelRegion;
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};

pub(crate) struct Locked<'a> {
    surface: &'a IOSurfaceRef,
    options: IOSurfaceLockOptions,
}

impl<'a> Locked<'a> {
    pub(crate) fn to_read(surface: &'a IOSurfaceRef) -> Option<Self> {
        Self::new(surface, IOSurfaceLockOptions::ReadOnly)
    }

    pub(crate) fn to_write(surface: &'a IOSurfaceRef) -> Option<Self> {
        Self::new(surface, IOSurfaceLockOptions::empty())
    }

    fn new(surface: &'a IOSurfaceRef, options: IOSurfaceLockOptions) -> Option<Self> {
        // SAFETY: a null seed is allowed.
        let result = unsafe { surface.lock(options, std::ptr::null_mut()) };
        (result == 0).then_some(Self { surface, options })
    }

    pub(crate) fn whole(&self) -> TexelRegion {
        TexelRegion {
            x: 0,
            y: 0,
            width: self.surface.width() as u32,
            height: self.surface.height() as u32,
        }
    }

    pub(crate) fn rows(&self, region: TexelRegion) -> impl Iterator<Item = &[u8]> {
        // SAFETY: the bytes are part of the surface, which is locked as long as `self` lives.
        (self.places(region)).map(|row| unsafe { row.as_ref() })
    }

    pub(crate) fn rows_mut(&mut self, region: TexelRegion) -> impl Iterator<Item = &mut [u8]> {
        // SAFETY: as in `rows`, and no two rows share a byte.
        (self.places(region)).map(|mut row| unsafe { row.as_mut() })
    }

    fn places(&self, region: TexelRegion) -> impl Iterator<Item = NonNull<[u8]>> + use<> {
        let whole = self.whole();
        assert!(region.is_within([whole.width, whole.height]));
        let [x, y, width, height] =
            [region.x, region.y, region.width, region.height].map(|side| side as usize);
        let base: NonNull<u8> = self.surface.base_address().cast();
        let stride = self.surface.bytes_per_row();
        (y..y + height).map(move |row| {
            // SAFETY: the region is inside of the surface, whose rows are `stride` bytes apart.
            let first = unsafe { base.add(row * stride + x * 4) };
            NonNull::slice_from_raw_parts(first, width * 4)
        })
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: the surface was locked with these same options.
        unsafe { (self.surface).unlock(self.options, std::ptr::null_mut()) };
    }
}
