# ADR-0025: Images as pictures, with a texture per image

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.7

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
The decoder wakes the shell through a `Waker` when an image is ready. An image no element shows is
kept, and the oldest ones past 16 MB of pixels are let go, or lent to the system (version 1.5).

Since version 1.2 every format but PNG is decoded by the system (ADR-0046); an image shown whole is
made to fit in its box rather than to cover it; an element whose box changes size shows its image at
the last size until the next is ready; and an element at rest grown has its images made finer
(ADR-0045).

### In memory once, on Apple systems (version 1.3)

Pixels were copied into each backend's surface or texture, so an image that showed cost them twice,
and the copy for Core Animation was made on the main thread, in the frame in which it came.

Now the thread that decodes an image puts it in a BGRA `IOSurface` before it hands it over. That
surface is what the layers show, and what Metal samples, through a texture made over it. `Image`
keeps either pixels of its own or some that a backend shares with the system (`SharedPixels`);
whoever else asks for them gets a copy. Without a window nothing but the processor reads them, and
they stay where they were. So do those of less than 256 KB in the simulator, where a layer shows a
`CGImage` (ADR-0035).

An image can change in part since then, for drawings that do (ADR-0085).

### At its own size (version 1.4)

`Fit::Center` shows an image in the middle of its box without scaling it: a point for each of its
pixels, or for as many as `pixels_per_point` says. A drawing and an icon of the system have their
size in points already, and are painted with a pixel for each of the screen.

Its size on the screen is known only once it is read, so the decoder tells it along with the pixels.
A photo shown so in a small box would take all of its own pixels, 48 MB for one of 4,000 x 3,000. Only
its middle is kept, as large as the box rounded up to a power of two, so that boxes of about the
same size share it and one that grows a little needs no other. The corners of the box cut the image
as deep as it reaches into them.

### Lent to the system while nothing shows it (version 1.5)

One picture as large as the screen of a phone at three pixels a point is 13 MB. A page of a few of
them did not fit in the 16 MB, so that each of its pictures was decoded again when somebody went
back to it.

On Apple's systems the memory of a surface can be volatile: the system may empty it once it is short
of memory, and counts nothing of it for the app. An image past the 16 MB becomes volatile
(`Image::lend`) and not gone, up to 256 MB of them, the oldest first. One that is shown again is
taken back (`Image::take_back`), which tells whether its pixels are still there; if not, it is
decoded as a new one. Only what the decoder made is lent, for the app may hold the pixels that it
gave. An app that goes out of sight lends all that it keeps.

### One request for an address, and one decode for a whole image (version 1.6)

An image that showed at a second size was decoded once more, and asked for once more if it came from a
server. The element of a map grows and shrinks all the time, and a photo that a finger enlarges does too.

The decoder tells whether an image has all the pixels of its file. One that has them serves every size that
would take more. Whoever wants an address that is asked for already waits for the same answer, whatever size
they want, and each size is decoded from that one. So an avatar in a list and in a header is one request.

Pixels that the app gave leave with the last element that shows them, if the app has them no more. They were
kept among the 16 MB, where nothing could ask for them. The copy of a thread that draws does not count as one
of the app (version 1.7): on Android it kept 15 MB of the pictures of an animation that was gone.

## Alternatives Considered

- **Keeping more in the memory of the app**, as the image caches of apps do, a fifth or a quarter of
  what a phone has. It is the memory that the system looks at when it ends an app in the background.
- **Lending every image that nothing shows, also the first 16 MB.** Two calls to the system for each
  row of a list that goes and comes.
- **Dropping the pixels once they were uploaded**, on every platform. When the scene goes from Core
  Animation to Metal, or a device is lost, each image would be decoded again, and the screen would
  be without them meanwhile.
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
skipped if no worker took it, its result dropped otherwise. With Vulkan and wgpu, and where the app
gives the pixels itself, a shown image costs them twice: in the scene and in the backend. Android's
own path draws from the scene's (ADR-0078). An element with `on_tap` and no background gets a
transparent quad, so an image in it takes taps.

What version 1.3 changed, on a MacBook M4, macOS 26.6.2, `--release`, runs in turns:

| | Before | After |
| --- | ---: | ---: |
| `examples/gallery --auto`, 60 pictures: memory | 47 MB | 38 MB |
| The same: main thread in a frame, median of 44 | 1.34 ms | 0.45 ms |
| `examples/feed`, 16 avatars of 96 pixels: memory | 22.05 MB | 21.71 MB |

What version 1.5 changed, on the same Mac: eight surfaces of 2,048 by 2,738 are 182 MB of the memory
of a process, 2.6 MB while they are lent, and 182 MB again. It takes 6 µs to lend one and 1 µs to
take it back, where decoding it takes 14 to 24 ms.

An image is lent as it leaves the scene, and the compositor may still show it for a frame or two. If
the system took its memory in that time, the picture would be empty in the last frame of its way out.
Android has no such memory for an app, so there the images past the 16 MB are still let go.

## Prior Art

- [`object-fit`](https://drafts.csswg.org/css-images-3/#the-object-fit) of CSS: `cover`, `contain`
  and `fill`.

## References

- [ADR-0002](adr-0002-columnar-scene-with-dirty-pages.md)
- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md)
- [ADR-0009](adr-0009-presenting-through-compositor-layers.md)
- `crates/aratu-image/`, `crates/aratu-ui/src/host/pictures.rs`
