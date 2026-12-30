# ADR-0159: Codes, Read by Code of Our Own

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

Apps show QR codes and bar codes and read them: a payment, a ticket, a product in a shop, a parcel, a bill. An iPhone
reads all of these in its camera. Android itself has nothing for it. Apps bring ML Kit, which is 2.4 MB larger, or some
200 KB that ask the services of Google for the rest and may wait for a download the first time. A phone without those
services has only the large one. Neither helps with a photo in a test on a computer, or on Linux.

## Decision

### One reader in Rust, for frames and for photos

`aratu-codes` reads QR codes of all 40 sizes, EAN-13 with the UPC-A in it, EAN-8, Code 128 and Interleaved 2 of 5. It
takes how bright each pixel is, and calls no other library. `read_codes(&photo, kinds)` is the same on every system.

On an iPhone the live camera is read by `AVCaptureMetadataOutput` all the same. The system does it outside of the app,
and no frame has to come into it. On Android the frames come from an `ImageReader`, some twelve in a second, and are
read where they are, on the thread of the camera.

### Edges to a part of a pixel, and no picture in black and white

A reader usually makes each pixel black or white first, by what is around it. That is where small, pale and noisy
codes are lost. This one goes along lines instead. An edge is where the brightness is in the middle between a bar and
the gap beside it, which is found between two pixels and is right for a blurred bar too. How much has to change to be
an edge depends on the contrast around it, and on the noise of the whole image.

- **Bars.** Their place is found by the gradients: many, and all in one direction. That direction is the way across,
  so a code may be turned by any angle. Seven lines are read over a place, and two have to agree. A digit is told by
  the sum of a bar and the gap beside it more than by each alone, as ink that spreads takes from one what it gives the
  other.
- **QR codes.** Three finder patterns have the ratios 1:1:3:1:1 on each line through their center. The timing pattern
  between two of them, counted, is the size of the code. What is further away looks smaller, by which the fourth
  corner is known, and the alignment pattern corrects it. Each module is the mean of five places in it, and is dark if
  it is darker than the nine by nine around it.
- **Blur.** What cannot be read is sharpened by the width of a module and read once more, twice at most.

### `on_code` says a code once

`camera.on_code([CodeKind::Qr], |code| …)` is called when a code comes into view, and again only once it was gone for
a second and a half. A camera sees the same code thirty times in a second, and each app would have to write that.

### An element that others can read

`qr_code(text)` and `bar_code(kind, text)` are black on white in both color schemes, with their margins. Each module
has the same number of whole pixels, so that none is gray or wider than others. They are written as the pixels of an
image, and an app that shows a code does not get the painter of `canvas` with it.

## Alternatives Considered

- **ML Kit on Android.** It reads more kinds, and codes that are more blurred. It needs the services of Google or
  2.4 MB, reads on one system only, and no test without a phone can have it.
- **ZXing or ZBar.** Both are proven. ZXing is in Java and would come into each app as a second language, and ZBar is
  C under the LGPL.
- **Vision on an iPhone, for photos as well.** An app would find other codes on each phone. Of 240 pictures that were
  drawn small, turned, leaning, blurred, noisy and in a shadow Vision read 138 right and one wrong, and this reader 160
  right and none wrong.
- **The position of each code**, to draw a frame around it. The preview is cut and turned by each system in its own
  way. It can come later without a change to `Code`.

## Consequences

### Positive

- An image of 1,280 × 720 takes 1.2 ms for QR codes and 0.9 ms for bars on an M4.
- An app that calls `on_code` is 98 KB larger on Android, and 17 KB on an iPhone. One that shows a QR code is 33 KB
  larger on both. With both features and no call it is as large as before.
- No service, no download and no network.
- A test holds a code before the camera with `show_code`, and reads the photo of one without a phone.

### Negative

- No Data Matrix, PDF417 or Aztec code, as on flights and medicine. Nobody asked for one yet.
- A code whose blur is wider than its modules is not read, and another frame has to do.
- The camera of an iPhone was not tried: a simulator has none. The tests give the app what the system would.

## Prior Art

- ZXing,
  [FinderPatternFinder](https://github.com/zxing/zxing/blob/master/core/src/main/java/com/google/zxing/qrcode/detector/FinderPatternFinder.java):
  each candidate for a finder pattern is checked again along the other axis.
- OpenCV,
  [Barcode Recognition](https://github.com/opencv/opencv/blob/4.x/doc/tutorials/others/barcode_detect_and_decode.markdown):
  bars are where the gradients of a patch agree on their direction, by averaged squares.
- Project Nayuki, [QR Code generator library](https://www.nayuki.io/page/qr-code-generator-library), for the number of
  data modules and the places of the alignment patterns as formulas instead of tables, and for the order of the steps.
- Apple, [AVCaptureMetadataOutput](https://developer.apple.com/documentation/avfoundation/avcapturemetadataoutput).
- Android,
  [Use multiple camera streams simultaneously](https://developer.android.com/media/camera/camera2/multiple-camera-streams-simultaneously):
  a preview, frames and photos at once are there on every phone.
- Google, [Scan barcodes with ML Kit on Android](https://developers.google.com/ml-kit/vision/barcode-scanning/android),
  for its two sizes.
- ISO/IEC 18004 (QR), 15417 (Code 128), 15420 (EAN) and 16390 (Interleaved 2 of 5). QR codes that Core Image drew were
  read in all sizes and with all levels of correction, and Vision read what this crate draws.

## References

- [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0112](adr-0112-images-for-the-app-itself.md)
- `crates/aratu-codes`, `crates/aratu-camera/src/codes.rs`, `examples/services/src/codes.rs`
