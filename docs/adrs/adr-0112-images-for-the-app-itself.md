# ADR-0112: Images for the App Itself

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

Aratu decoded images to show them, at the size they are shown, and gave their pixels to nobody. An
app does more with a photo: it asks how large it is before all of it is here, takes a square out of
it, makes it smaller and sends it as a JPEG. For that it had to bring a crate with decoders of its
own, beside those of Aratu, which do not read all that the phone does.

## Decision

**A module `images` with functions over `Image`**: `size_of`, `decode`, `encode`, `crop`, `resize`,
`turn`, `mirror`, `draw_over`, `blank` and `draw`, which draws one as a `canvas`. An `Image` does
not change, so each gives another one. The operations are in `aratu-image`, and know nothing of a
system.

**They block, and may run on any thread.** `background(move || ...)` takes them off the screen, one
or a chain of them, and its result is awaited. A second set of functions that return futures would
hide where the work is done, and start a thread for each step.

**The system reads and writes the formats that lose quality**: Image I/O writes JPEG and HEIC, and
`AndroidBitmap_compress` JPEG. Android writes no HEIC, and another desktop system writes neither:
they answer `Error::Unwritable`. PNG is read and written by Aratu, the same everywhere.

**A JPEG has white where the image is clear**, as in UIKit. Android would leave it black, and so
would Image I/O.

**`size_of` reads the headers itself**, of PNG, JPEG, GIF, WebP, BMP, HEIF and SVG, and tells the
size in which the photo is seen, turned if its camera was. It answers `None` until enough bytes are
here, never a wrong size. The decoder of a system wants the file as a whole.

**An app may decode a photo as a whole**, however large. What is decoded for the screen still ends
at 4,096 pixels a side, which every GPU takes.

**An SVG is as large as it asks to be**, by its `width` and `height`, and has the size of its view
box only without them. It had always that of the view box, also where it shows at its own size,
unlike in a browser.

## Alternatives Considered

- **The `image` crate.** It has all of this but HEIC, and its own decoders. An app would carry two
  of each format.
- **Methods of `Image`.** It is in `aratu-scene`, which holds data and knows no format. A trait
  would have to be imported before any of them is found.
- **To let the system scale and turn**, with Core Graphics and `Bitmap`. The results would differ by
  a few levels between the phones, and a call into the virtual machine of Android would copy the
  pixels twice.
- **To cut and scale while decoding.** A JPEG can be read in part, and `decode` with `Size::Within`
  already does the scaling in there. A part of a photo is cut 0.9 ms after it is decoded.

## Consequences

On the M4, a photo of 4,032 x 3,024 pixels, the least of five:

| What | Time |
|---|---:|
| `size_of` a HEIC | 0.04 µs |
| `crop` to 3,000 x 2,000 | 0.9 ms |
| `turn` by a quarter | 9 ms |
| `turn` by 10 degrees | 74 ms |
| `mirror` | 4.7 ms |
| `resize` to 1,600 x 1,200 | 22 ms |
| `resize` to 5,000 x 3,750 | 45 ms |
| `encode` as PNG, JPEG, HEIC | 53, 31, 78 ms |
| `decode` a JPEG, whole and within 1,600 | 82, 29 ms |

- Each step holds the pixels of its result: 48 MB for such a photo. A chain of three has two at
  once.
- A part of a pixel is lost at each step that is not whole: a photo that is turned by 10 degrees and
  back is less sharp.
- What a photo says of its camera and its place is not kept, which is what an app that shares it
  often wants, and not always.
- An app that does not use them carries none of it.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0046](adr-0046-images-read-as-the-system-reads-them.md)
- `crates/aratu-image/src/edit.rs`, `crates/aratu-image/src/header.rs`,
  `crates/aratu-ui/src/images.rs`, `crates/aratu-metal/src/image_files.rs`,
  `crates/aratu-android/src/images.rs`
