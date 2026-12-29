//! Images whose pixels are in a surface, which Core Animation and Metal read in place.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aratu_scene::{Image, SharedPixels, TexelRegion};
use objc2_core_foundation::CFRetained;
use objc2_io_surface::{IOSurfacePurgeabilityState, IOSurfaceRef};

use crate::locked::Locked;
use crate::surface::bgra_surface;

const LEAST_WHERE_SURFACES_ARE_SLOW: usize = 256 << 10;
// Besides the one shown: the one before it, which may still be on the screen, and one to write to.
const FEWEST_SPARES: usize = 2;
const MOST_SPARES: usize = 3;

struct SurfacePixels {
    surface: CFRetained<IOSurfaceRef>,
    spares: Mutex<Vec<Spare>>,
}

struct Spare {
    pixels: Arc<SurfacePixels>,
    stale: Vec<TexelRegion>,
}

// SAFETY: a surface may be used from any thread, and one is only written while nothing shows it.
unsafe impl Send for SurfacePixels {}
// SAFETY: as above.
unsafe impl Sync for SurfacePixels {}

impl SharedPixels for SurfacePixels {
    fn copy(&self) -> Vec<u8> {
        read_rgba(&self.surface)
    }

    fn texel(&self, [x, y]: [u32; 2]) -> Option<[u8; 4]> {
        let (width, height) = (1, 1);
        let texel = TexelRegion {
            x,
            y,
            width,
            height,
        };
        let shown = Locked::to_read(&self.surface)?;
        let [blue, green, red, alpha] = shown.rows(texel).next()?.try_into().ok()?;
        Some([red, green, blue, alpha])
    }

    fn with_rows(
        self: Arc<Self>,
        regions: &[TexelRegion],
        rows: &mut dyn Iterator<Item = &[u8]>,
    ) -> Option<Arc<dyn SharedPixels>> {
        let mut spares = std::mem::take(&mut *self.spares());
        let shown = Locked::to_read(&self.surface)?;
        let (surface, mut stale) = if let Some(spare) = take_free(&mut spares) {
            (spare.pixels.surface.clone(), spare.stale)
        } else {
            let whole = shown.whole();
            (bgra_surface(whole.width, whole.height)?, vec![whole])
        };
        let mut texels = Locked::to_write(&surface)?;
        for region in stale.iter().flat_map(|stale| stale.outside_of(regions)) {
            for (to, from) in texels.rows_mut(region).zip(shown.rows(region)) {
                to.copy_from_slice(from);
            }
        }
        for region in regions {
            for (to, from) in texels.rows_mut(*region).zip(&mut *rows) {
                write_bgra(to, from);
            }
        }
        drop((texels, shown));
        for spare in &mut spares {
            spare.stale.extend(regions);
        }
        stale.clear();
        stale.extend(regions);
        spares.push(Spare {
            pixels: self,
            stale,
        });
        let spares = Mutex::new(spares);
        Some(Arc::new(Self { surface, spares }))
    }

    fn settle(&self) {
        self.spares().clear();
    }

    fn lend(&self) -> bool {
        self.settle();
        let volatile = IOSurfacePurgeabilityState::PurgeableVolatile;
        !self.surface.is_in_use() && self.change_state(volatile).is_some()
    }

    fn take_back(&self) -> bool {
        let before = self.change_state(IOSurfacePurgeabilityState::PurgeableNonVolatile);
        before.is_some_and(|before| before != IOSurfacePurgeabilityState::PurgeableEmpty)
    }
}

impl SurfacePixels {
    // Returns the one it had.
    fn change_state(&self, to: IOSurfacePurgeabilityState) -> Option<IOSurfacePurgeabilityState> {
        let mut before = 0;
        // SAFETY: the number that it writes to outlives the call.
        let failed = unsafe { self.surface.set_purgeable(to.0, &raw mut before) };
        (failed == 0).then_some(IOSurfacePurgeabilityState(before))
    }

    fn spares(&self) -> MutexGuard<'_, Vec<Spare>> {
        self.spares.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Spare {
    fn is_free(&self) -> bool {
        Arc::strong_count(&self.pixels) == 1 && !self.pixels.surface.is_in_use()
    }
}

// A surface that was just shown is not in use until the compositor takes it, so that only the
// oldest one counts.
fn take_free(spares: &mut Vec<Spare>) -> Option<Spare> {
    let is_free = spares.len() >= FEWEST_SPARES && spares[0].is_free();
    let oldest = (is_free || spares.len() == MOST_SPARES).then(|| spares.remove(0));
    oldest.filter(|_| is_free)
}

fn write_bgra(to: &mut [u8], rgba: &[u8]) {
    let ((to, _), (from, _)) = (to.as_chunks_mut::<4>(), rgba.as_chunks::<4>());
    for (to, [r, g, b, a]) in to.iter_mut().zip(from) {
        *to = [*b, *g, *r, *a];
    }
}

pub(crate) fn read_rgba(surface: &IOSurfaceRef) -> Vec<u8> {
    let Some(texels) = Locked::to_read(surface) else {
        return Vec::new();
    };
    let whole = texels.whole();
    let mut rgba = Vec::with_capacity(whole.width as usize * whole.height as usize * 4);
    for row in texels.rows(whole) {
        let (row, _) = row.as_chunks::<4>();
        rgba.extend(row.iter().flat_map(|[b, g, r, a]| [*r, *g, *b, *a]));
    }
    rgba
}

pub(crate) fn surface_with(
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Option<CFRetained<IOSurfaceRef>> {
    let surface = bgra_surface(width, height)?;
    let mut texels = Locked::to_write(&surface)?;
    let rows = pixels.chunks_exact(width as usize * 4);
    for (to, from) in texels.rows_mut(texels.whole()).zip(rows) {
        write_bgra(to, from);
    }
    drop(texels);
    Some(surface)
}

pub(crate) fn surface_of(image: &Image) -> Option<&CFRetained<IOSurfaceRef>> {
    let pixels = image.shared_pixels()?.downcast_ref::<SurfacePixels>()?;
    Some(&pixels.surface)
}

/// Moves the pixels of an image to a surface. It is the same image if there is no memory for one.
pub fn share_image(image: Image) -> Image {
    if image.shared_pixels().is_some() {
        return image;
    }
    share_pixels(image.width(), image.height(), &image.pixels()).unwrap_or(image)
}

pub(crate) fn is_worth_a_surface(bytes: usize) -> bool {
    !cfg!(stills) || bytes >= LEAST_WHERE_SURFACES_ARE_SLOW
}

/// Makes an image of premultiplied RGBA rows, kept in a surface, unless there is no memory for one.
pub fn share_pixels(width: u32, height: u32, pixels: &[u8]) -> Option<Image> {
    if !is_worth_a_surface(pixels.len()) {
        return None;
    }
    let pixels = Arc::new(SurfacePixels {
        surface: surface_with(width, height, pixels)?,
        spares: Mutex::default(),
    });
    Some(Image::shared(width, height, pixels))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use aratu_scene::Images;

    use super::*;

    #[test]
    fn a_shared_image_has_the_same_pixels() {
        let pixels: Vec<u8> = (0..7 * 5 * 4).map(|byte| byte as u8).collect();
        let own = Image::new(7, 5, pixels).expect("four bytes a texel");
        let shared = share_image(own.clone());
        assert_eq!(surface_of(&shared).is_some(), !cfg!(stills));
        assert_eq!(shared.pixels(), own.pixels());
        assert_eq!(share_image(shared.clone()), shared, "moved once");
    }

    #[test]
    fn a_lent_image_has_its_pixels_until_the_system_takes_them() {
        let Some(image) = shared_image() else {
            return;
        };
        let surface = surface_of(&image).expect("a surface").clone();
        surface.increment_use_count();
        assert!(!image.lend(), "not while it is on the screen");
        surface.decrement_use_count();
        let pixels = image.pixels().into_owned();
        assert!(image.lend() && image.take_back());
        assert_eq!(*image.pixels(), *pixels);

        assert!(image.lend());
        let empty = IOSurfacePurgeabilityState::PurgeableEmpty;
        // SAFETY: no old state is asked for.
        let failed = unsafe { surface.set_purgeable(empty.0, std::ptr::null_mut()) };
        assert_eq!(failed, 0);
        assert!(!image.take_back(), "as when the memory was needed");
    }

    fn write_step(image: &mut Image, step: u8) {
        let at = u16::from(step);
        let regions = [
            [at * 7 % 31, at * 5 % 23, 9, 7],
            [at * 3 % 35, at * 11 % 28, 5, 2],
        ];
        let row = |width| [step, 100 + step, 200 - step, 255].repeat(width);
        let (wide, narrow) = (row(9), row(5));
        let rows = [&wide[..]; 7].into_iter().chain([&narrow[..]; 2]);
        assert!(image.write_parts(&regions.map(TexelRegion::from), rows));
    }

    fn change(image: &mut Image, step: u8) -> CFRetained<IOSurfaceRef> {
        write_step(image, step);
        surface_of(image).expect("a surface").clone()
    }

    fn shared_image() -> Option<Image> {
        share_pixels(40, 30, &[9; 40 * 30 * 4])
    }

    fn how_many(surfaces: impl IntoIterator<Item = CFRetained<IOSurfaceRef>>) -> usize {
        let addresses = surfaces.into_iter().map(|surface| surface.id());
        addresses.collect::<HashSet<_>>().len()
    }

    #[test]
    fn a_shared_image_changes_in_part_with_three_surfaces() {
        let Some(mut shared) = shared_image() else {
            return;
        };
        let mut own = Image::new(40, 30, vec![9; 40 * 30 * 4]).expect("four bytes a texel");
        let surfaces = (0..24).map(|step| {
            let surface = change(&mut shared, step);
            write_step(&mut own, step);
            assert_eq!(shared.pixels(), own.pixels(), "after step {step}");
            surface
        });
        assert_eq!(how_many(surfaces), 3);
    }

    #[test]
    fn a_surface_that_is_shown_for_long_is_not_written() {
        let Some(mut image) = shared_image() else {
            return;
        };
        let mut shown = change(&mut image, 0);
        let mut surfaces = vec![shown.clone()];
        shown.increment_use_count();
        for step in 1..=3 {
            surfaces.push(change(&mut image, step));
        }
        assert_eq!(how_many(surfaces.clone()), 4, "one more while it is shown");
        shown.decrement_use_count();
        surfaces.extend((4..24).map(|step| change(&mut image, step)));
        assert_eq!(
            how_many(surfaces.clone()),
            4,
            "which take turns from then on"
        );

        shown = change(&mut image, 24);
        shown.increment_use_count();
        let kept = read_rgba(&shown);
        surfaces.extend((25..40).map(|step| change(&mut image, step)));
        assert_eq!(
            how_many(surfaces),
            5,
            "another takes the place of one shown forever"
        );
        assert_eq!(read_rgba(&shown), kept);
        shown.decrement_use_count();
    }

    #[test]
    fn what_holds_a_shared_image_keeps_its_pixels() {
        let Some(mut image) = shared_image() else {
            return;
        };
        let held: Vec<(Image, Vec<u8>)> = (0..12)
            .map(|step| {
                change(&mut image, step);
                (image.clone(), image.pixels().into_owned())
            })
            .collect();
        for (step, (image, pixels)) in held.iter().enumerate() {
            assert_eq!(*image.pixels(), **pixels, "of step {step}");
        }
    }

    #[test]
    fn an_image_that_settles_keeps_no_surface_but_its_own() {
        let mut images = Images::default();
        let Some(image) = shared_image() else {
            return;
        };
        let id = images.insert(image);
        for _ in 0..4 {
            images.update(id, TexelRegion::from([2, 2, 3, 1]), [&[1; 12][..]]);
        }
        let spares = |images: &Images| {
            let pixels = images.get(id)?.shared_pixels()?;
            Some(pixels.downcast_ref::<SurfacePixels>()?.spares().len())
        };
        assert_eq!(spares(&images), Some(FEWEST_SPARES));
        images.settle(id);
        assert_eq!(spares(&images), Some(0));
    }
}
