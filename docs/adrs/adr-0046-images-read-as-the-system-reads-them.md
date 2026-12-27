# ADR-0046: Images read as the system reads them

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-27
**Version:** 1.2

---

## Context

Images were decoded by crates of our own, `png` and `zune-jpeg`, and shrunk to the size shown
(ADR-0025). That left out what phones are full of: an iPhone takes photos in HEIC, in Display P3,
and on its side with an EXIF orientation that says which way is up; the web sends WebP and AVIF. A
JPEG was decoded whole and then shrunk, where the systems decode it at a half, a quarter or an
eighth of its size in the transform itself.

Both systems Aratu runs on have a decoder that does all of it: Image I/O on Apple systems, and
`AImageDecoder` on Android from API 30, Aratu's least.

## Decision

**Every image but a PNG is read by the system.** On Apple systems Image I/O makes it with
`CGImageSourceCreateThumbnailAtIndex`, upright, with its longer side as long as needed, and draws it
into an sRGB context with alpha multiplied in. On Android `AImageDecoder` makes it at the size
needed, in RGBA and in sRGB, upright. Each is a function of the platform's crate that `aratu_shell`
hands out, as it does the color glyphs (ADR-0029), and the decoder threads call it with how large to
make an image by how large it is. PNG stays ours, which is faster; systems with no decoder of their
own keep `zune-jpeg`.

**A PNG is read a row at a time** (version 1.1, `png_file.rs`). Each row is premultiplied as it comes
and goes on to what makes the image smaller, so that a large file that shows small is never in
memory as a whole. Only the rows of an interlaced file come in no order. What makes it smaller adds
up the rows that go into one in whole numbers, eight texels at a time, and squeezes their mean
across (`resize.rs`).

**As large as it shows, and no larger.** An image that covers or fills its box is made to cover it;
one shown whole is made to fit in it (`Size::Covering`, `Size::Within`). Never larger than it is,
nor past 4,096 pixels a side, which every GPU takes as a texture. Shrinking goes a row at a time.

**A frame of a file that moves is a still file** (version 1.2, ADR-0136). Each frame of a GIF, a WebP
or a PNG is cut out as a file of its own, which the same decoders read, and what it is a part of is
put together in `aratu-image`. So a system needs no other function for them.

## Alternatives Considered

- **Our crates alone**, and more of them for HEIC, WebP and AVIF. A larger library, the cost of a
  whole decode before shrinking, colors and orientation to handle by hand, and HEVC's patents.
- **The systems for PNG too.** Slower on the Mac, 30 to 38 ms against 18 to 23 for a PNG of 2,016 by
  1,512, and the pixels of an interface's images would differ between systems.
- **`BitmapFactory` with `inSampleSize`**, through JNI. Older and in powers of two only, and it
  leaves the orientation to the app.

## Consequences

A JPEG of 4,032 by 3,024, 2.6 MB, medians of seven, on a MacBook M4 (macOS 26.6.2) and on the
Android 17 emulator:

| | Before | After |
| --- | ---: | ---: |
| Mac, made 1,206 wide, ms | 52 | 25 |
| Mac, made 128 wide, ms | 58 | 15 |
| Emulator, made 1,206 wide, ms | 117 | 37 |
| Emulator, made 128 wide, ms | 69 | 21 |
| Mac, peak memory, MB | 121 | 42 |

Shrinking by rows alone took the peak to 62 MB. A HEIC of the same photo is made 1,206 wide in 34 ms
on the Mac; the first one in a process takes 327 ms. On the emulator, outside an app,
`AImageDecoder` turned the HEIC down after 3 s; it was not tried in an app. The tests read a JPEG,
one taken on its side and one in Display P3 on both systems, and a HEIC on Apple systems; the P3 red
comes out as sRGB's within 3 levels.

Eight PNGs of an app with many photographs, 1,386 by 1,764 to 2,048 by 2,738, which are 118 MB of
pixels, read by the program as it was and as it is in turns, the least of each, `--release`:

| | Before version 1.1 | After | Image I/O |
| --- | ---: | ---: | ---: |
| At their own size, millions of cycles | 228 | 169 | 1,018 |
| Made half as large, millions of cycles | 456 | 257 | 951 |
| Made half as large, millions of instructions | 2,636 | 1,004 | 4,270 |
| The largest, made half as large: peak memory, MB | 31.7 | 9.3 | |

A photo shown whole on a phone held upright was made 3,499 by 2,624, 36.7 MB, and is now 1,216 by
912, 4.4 MB, and as much again in the backend. The Android library of `examples/mail` is 126 KB
smaller without `zune-jpeg`.

Two systems decode, and their pixels differ by a few levels from each other and from what Aratu made
before. A format a system cannot read shows nothing, as before.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0029](adr-0029-color-glyphs-as-pictures-and-the-platforms-fallback.md),
  [ADR-0045](adr-0045-fingers-pinches-and-an-element-that-enlarges.md),
  [ADR-0136](adr-0136-what-every-second-app-needs.md)
- `crates/aratu-image/src/lib.rs`, `crates/aratu-metal/src/images.rs`,
  `crates/aratu-android/src/images.rs`, `crates/aratu-shell/src/lib.rs`
