# ADR-0154: An App Has Only What It Shows

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.1

---

## Context

The app of xplat-benchmarks shows boxes and texts. Its library for Android had 3,145,920 bytes on 2026-12-24 and
4,186,648 five days later, though the app itself had not changed: a third more, and most of it for features that it does
not use.

What an app shows is data. `image(photo)` makes an element that says what to show, and the host reads that later, in
one `match` over everything that an element can be. The linker keeps each function that another one names, so this
`match` kept all of them. An app of texts had the threads that decode images, the reader of SVG with its filters, and
what paints a canvas.

## Decision

### What reads or paints something comes with the element that shows it

The function that makes the element puts pointers into it, and the host calls those:

- `image` and `preload_image` bring an `ImageReader`: what makes the decoder, and what covers a shape at once.
- `Icon::new` brings the function that reads its SVG, and that one brings what paints it. `Icon::system` has neither.
- A drawing on a `canvas` brings its painter. It has no `ImageReader` since version 1.1, as nothing of it is in a file.

Nothing but these functions names the code. An app that never calls `image` has no mention of a decoder, and the
linker leaves it out. The app says nothing about it, in its code or in its `Cargo.toml`.

### For large code that seldom runs

No function can be written into its caller through a pointer, and a pointer takes 8 bytes of each element that has
one. So this is for what is some 10 KB or more, and does work of microseconds when it runs, as a decoder does. What
works in each frame is called by its name.

### Few things are sorted in place

`sort_by_key` of the standard library is 2 to 6 KB of code for each type that it sorts. The shadows of a box, and the
elements of one key, are two or three, and are now sorted by one short loop.

### The shaper is built for size

`harfrust` joins the packages that `aratu build` builds for size. It is 96 KB smaller by that. A word is shaped once
and kept, and a first frame of texts takes 0 to 0.3% more instructions, or 0.2 to 0.8% in Hindi.

## Alternatives Considered

- **Features in `Cargo.toml`**, as `components` or `web`. They fit what has a crate of its own. For an image an app
  would have to say twice what it uses, and a library of components could only turn all of them on.
- **`read-fonts` for size as well.** 84 KB smaller, for 1 to 2% more instructions in a first frame, and 6% in Hindi.
- **`aratu-ui` for size.** A frame takes 28% more instructions. With `opt-level = 2` it takes 1 to 4% more.
- **A trait object for each kind of element.** The host would know none of them by name, and all of a mount would go
  through pointers, also where the code is small and runs a thousand times for a screen.

## Consequences

### Positive

- The library of that app, with `ship` and the NDK 27.1:

  | | Bytes | | `xz` |
  | --- | ---: | ---: | ---: |
  | Before | 4,186,648 | | 1,639,760 |
  | A few things sorted in place, and what a mount puts off kept once | 4,163,208 | -0.6% | 1,630,560 |
  | The decoder with `image`, and the reader of SVG with `Icon::new` | 4,022,880 | -3.4% | 1,574,888 |
  | The painter with `canvas` | 3,953,664 | -1.7% | 1,544,096 |
  | The shaper for size | 3,857,240 | -2.4% | 1,511,136 |

- An app with a canvas and no image is 137,136 bytes smaller without that reader, and one with a chart 96,752 (version
  1.1).
- A frame takes no more instructions than before, by `bench/frames`.

### Negative

- **An app that shows an image, an icon and a canvas has all of it**, as before. What it saves is 120 KB, of the shaper
  and the sorts.
- A list of what an element is no longer says all that Aratu does with it: the way to the decoder goes through a value.
- Nothing fails when somebody calls such code by its name again. Only the size of the library tells it, which is in
  the check of each pull request.

## Prior Art

- rustls, [`limitedclient`](https://github.com/rustls/rustls/blob/v/0.23.32/examples/src/bin/limitedclient.rs): the
  cipher suites are values of the configuration, so that those that a program does not name can be discarded by the
  linker. Here the values are elements, and the app does not choose anything.
- rustls, [Remove FFDHE constants from programs that don't use
  FFDHE](https://github.com/rustls/rustls/pull/2092): one function named all groups, and kept the constants of each in
  every program. They are now named by the group that needs them.
- Cargo, [Profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#overrides): a level of optimization for
  each package.

## References

- [ADR-0058](adr-0058-glyphs-drawn-by-a-rasterizer-of-our-own.md),
  [ADR-0079](adr-0079-the-functions-that-run-side-by-side.md),
  [ADR-0085](adr-0085-drawings-by-the-app.md)
- `docs/benchmarks/2026-12-21-library-size.md`
- `crates/aratu-ui/src/host/pictures/loading.rs`, `crates/aratu-text/src/icons.rs`, `crates/aratu-ui/src/canvas.rs`
