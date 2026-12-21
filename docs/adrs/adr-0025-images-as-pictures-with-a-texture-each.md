# ADR-0025: Images as pictures, with a texture per image

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.2

---

## Context

A feed, a profile or a chat shows images: avatars a few dozen points wide repeated over many
rows, and photos as wide as the screen. The scene had quads and glyphs only. Images differ from
glyphs in three ways: they are in color, a photo is far larger than any glyph, and an image that
scrolls out of a list may never come back, so it has to be evicted.

Decoding is the expensive part. A JPEG of a few megapixels takes milliseconds to decode, and the
same photo shown in a 100-point box needs a few hundred pixels across, not thousands.

## Decision

**In the scene.** `Images` holds decoded images as premultiplied RGBA under ids with a slot and a
generation, and counts removals. Each layer gains a third store, `pictures`, painted after its
quads and before its glyphs: an `ImageStyle` names the image's slot, the source rectangle in
texels and a corner radius. Consecutive pictures of one image form a `PictureRun`.

**On the GPU (Metal and wgpu).** Each image a picture shows gets a texture for its slot's
generation; a removal makes the backend drop the textures whose generation no longer matches.
A run is one draw call. The fragment shader clamps the sample to the texel centers of the source,
so a crop never takes in the texels around it, and rounds the corners with the same distance
function as quads.

**On compositor layers.** Each picture is a `CALayer` whose contents are a BGRA `IOSurface` of
the image, one per slot, with the source as the contents rectangle. An edge of the source inside
the image moves in by half a texel, because the compositor samples beyond the rectangle.

**In the UI.** `image()` takes pixels, static or shared bytes, or a file, fixed or from a closure,
and fills its box by `Cover`, `Contain` or `Fill`. Encoded images are decoded by `aratu-image` on
worker threads, PNG through `png` and JPEG through `zune-jpeg`, then shrunk by area averaging to
the smallest size that covers the box in pixels, rounded up to a multiple of 16; never enlarged.
One decode serves every element with the same origin and size: bytes by address, files by path.
The decoder wakes the shell through a `Waker` when an image is ready. An image no element shows
waits among the spares, and the oldest spares are removed past 16 MB of pixels.

Since version 1.2 every format but PNG is decoded by the system (ADR-0046); an image shown whole is
made to fit in its box rather than to cover it; an element whose box changes size shows its image at
the last size until the next is ready; and an element at rest grown has its images made finer
(ADR-0045).

## Alternatives Considered

- **RGBA atlas pages, as for glyphs.** One draw call per layer, but a page is allocated whole
  (16 MB at 2,048 x 2,048), a photo can fill one, and freeing an image leaves a hole that an
  allocator with deallocation has to manage.
- **Bindless textures** (Metal argument buffers, wgpu binding arrays). One draw call for every
  image in a layer. Not available on every Android GPU through wgpu; worth measuring on Apple
  once a scene shows many distinct images at once.
- **The platform's decoders** (ImageIO, `BitmapFactory`). Faster on some formats and able to
  decode JPEG at a fraction of its size directly, but two implementations whose pixels differ,
  and no HEIC or WebP needed yet.
- **Decoding at the image's own size.** A 4,000 x 3,000 photo takes 48 MB decoded, whatever box
  shows it.

## Consequences

The feed benchmark ([report](../benchmarks/2026-12-20-macos-feed.md)) scrolls 16 avatars over
100,000 posts with 3.2 to 4.2 times less process CPU than `NSTableView`.

A layer showing several images issues a draw call per run of the same image, so ten distinct avatars
on screen are about ten draw calls. A box that changes size decodes again, at the new size; there
are no mipmaps, so a box that shrinks after the decode samples a larger image. When the last element
waiting for an image leaves before its decode is done, the request is cancelled (version 1.1):
skipped if no worker took it, its result dropped otherwise. Pixels are copied once into each
backend's texture or surface, so a shown image costs its pixels twice: in the scene and in the
backend. An element with `on_tap` and no background gets a transparent quad, so an image in it takes
taps.

## References

- [ADR-0002](adr-0002-columnar-scene-with-dirty-pages.md)
- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md)
- [ADR-0009](adr-0009-presenting-through-compositor-layers.md)
- `crates/aratu-image/`, `crates/aratu-ui/src/host/pictures.rs`
