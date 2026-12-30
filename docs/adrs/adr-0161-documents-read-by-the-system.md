# ADR-0161: Documents That the System Reads

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

Bills, contracts and tickets come as PDF, and an app that has one wants it read on the same screen, and not in another
app. An attachment can also be a table or a letter, for which nobody writes a viewer: the phone has one.

Both systems read a PDF. An iPhone has PDFKit, with a view of its own. Android has `PdfRenderer`, which draws a page
into an image and has no view. AndroidX has one, with Kotlin and Compose behind it. Kits of plugins put PDFium into the app,
some megabytes for each processor.

## Decision

### The system draws the pages, and Aratu shows them

`Document::open(file).await` opens a PDF, and `pdf(&document)` shows it, in `aratu-pdf` behind the feature `pdf`. PDFKit
and `PdfRenderer` each draw a part of a page into an image. All around that is of Aratu, and the same on both: the pages
under each other in a `both_ways` scroll (ADR-0110), two fingers that zoom, two taps, and the page in a signal. Bars of
the app cover it as they do a list.

PDFKit draws them and not Core Graphics, which leaves out what somebody wrote into a form.

### A page is as wide as the view, and sharp as it rests

- **Near pages alone are elements**, those within three quarters of a view. One that leaves stays until it is one and a
  half away. A page of a phone has 7 MB as an image.
- **A page that is nearer is drawn again**, only what is seen of it and 48 points around, in all its pixels. The image
  of the whole page stays under it, for what comes in from the side. One such part is drawn at a time, and none while
  the pages fly by.
- **A zoom changes one signal**, from which the places and sizes of two or three pages follow, and both positions of the
  scroll with it, so that what is between the fingers stays there.

### A thread for each document

A page takes from a few milliseconds to some hundred, and `PdfRenderer` has one page open at a time. So a document has a
thread, which ends with the last copy of it. It draws what is nearest to the page in sight first, and leaves out what
nobody waits for any more.

### What a screen reader gets

A page is an element that says which one it is, and has its words as its value while a screen reader is on.

### In a test

A document has three white pages, unless `open_documents_with` says otherwise. So a test on Linux is the same as one on
macOS, and none depends on how a system draws a letter.

### Any other file is for the viewer of the phone

`open_file(path)`, of `system`, shows a file in Quick Look on an iPhone, and on Android in an app that the user has for
it.

## Alternatives Considered

- **`PDFView` as a native view on an iPhone.** Selecting and searching text would be there. Android has none, the two
  would be used in different ways, and a test without a window sees nothing.
- **PDFium in the app.** It draws the same everywhere, also on Linux and Windows, and can fill in forms. It is 5 MB more
  for each processor, and somebody has to follow its security fixes, which the systems do by themselves.
- **Pages in a `list`.** Its rows keep the width of the widest that was in sight, so a view that was zoomed would stay
  wide, and it makes rows some screens ahead, each with an image of 7 MB.
- **Tiles**, as a map has. A system goes through a whole page for each of them, so twelve tiles take twelve times as
  long as one part of the same size.

## Consequences

### Positive

- An app that shows a bill is as large as before, but for the code of the viewer.
- Nothing of a document leaves the phone.

### Negative

- No text can be selected, links in a page do nothing, and nothing is searched for the user. `text_of` has the words for
  an app that searches.
- Before Android 15 there are no words, no notes in a page, and no password.
- Linux and Windows open no PDF: `Error::Unsupported`.
- A document of thousands of pages is placed to half a point where it is seen from nearest.

## Prior Art

- [PdfRenderer](https://developer.android.com/reference/android/graphics/pdf/PdfRenderer), of Android.
- [QLPreviewController](https://developer.apple.com/documentation/quicklook/qlpreviewcontroller), of Apple.
- [androidx.pdf](https://developer.android.com/jetpack/androidx/releases/pdf), the viewer of Android for apps in Kotlin.
- [pdfrx](https://pub.dev/packages/pdfrx) for Flutter and
  [react-native-pdf](https://github.com/wonday/react-native-pdf), both with PDFium inside of the app, for what a viewer
  is asked to do: zoom by two taps, and go to a page.

## References

- [ADR-0110](adr-0110-content-that-scrolls-both-ways.md), ADR-0129, ADR-0140
- `crates/aratu-pdf/src/view.rs`, `crates/aratu-pdf/src/worker.rs`, `examples/services/src/bill.rs`
