# The size of the Android library

What each step takes off `libmail.so`, `examples/mail` for arm64 with the `ship` profile (fat LTO,
one codegen unit, `panic = "abort"`, stripped) and the NDK 27.1. The library is stored in the APK as
it is, to be mapped and not copied.

| | Bytes | |
| --- | ---: | ---: |
| Before | 3,665,096 | |
| Relocations packed as `relr`, which Android 11 reads | 3,512,208 | -4.2% |
| Functions with the same code folded into one (`--icf=all`) | 3,463,856 | -1.4% |
| `zeno`, `skrifa`, `swash`, `jni` and `android-activity` built for size | 3,283,056 | -5.2% |

The APKs of the examples went from 3.66 to 3.71 MB to 3.29 to 3.33 MB.

On 2026-12-22, with the same tools, `xz -9e` for what a store sends:

| | Bytes | | `xz` |
| --- | ---: | ---: | ---: |
| Before | 3,251,560 | | 1,176,128 |
| A rasterizer of our own, no `swash` and no `zeno` (ADR-0058) | 2,919,936 | -10.2% | 1,076,308 |
| Numbers sorted instead of structures, or kept in order | 2,867,104 | -1.8% | 1,058,172 |
| One text engine, no cosmic-text (ADR-0059) | 2,692,024 | -6.1% | 1,006,044 |
| `aratu-shell` and `aratu-android` built for size | 2,646,392 | -1.7% | 996,796 |

On 2026-12-24 it has 3,104,992 bytes, and 1,196,216 with `xz`. Since then came the drawing by the
processor and the surfaces of Android (ADR-0077, ADR-0078), among others. Its functions are in
another order (ADR-0079), which left the size as it was.

On 2026-12-27 the app that `aratu new` makes, with `components` and `system`, for arm64:

| | Bytes | | `xz` |
| --- | ---: | ---: | ---: |
| With the filters of SVG (ADR-0062) | 4,064,144 | | 1,563,296 |
| `aratu-shell`, `aratu-android`, `aratu-svg` and `jni` for size, as in the examples | 3,926,168 | -3.4% | 1,535,628 |

Until then only the examples had that, by the `ship` profile of this repository. `aratu build` gives
it to every app now.

On 2026-12-29 the app of xplat-benchmarks, which shows boxes and texts and had not changed itself, had
grown from 3,145,920 bytes on 24 December to 4,186,648. Since that day an app has only what it shows,
and `harfrust` is built for size too (ADR-0154):

| | Bytes | | `xz` |
| --- | ---: | ---: | ---: |
| Before | 4,186,648 | | 1,639,760 |
| A few things sorted in place, and what a mount puts off kept once | 4,163,208 | -0.6% | 1,630,560 |
| The decoder with `image`, and the reader of SVG with `Icon::new` | 4,022,880 | -3.4% | 1,574,888 |
| The painter with `canvas` | 3,953,664 | -1.7% | 1,544,096 |
| The shaper for size | 3,857,240 | -2.4% | 1,511,136 |

What is left of the growth is in every app: 430 KB of it in `aratu-ui`, for gestures, screens, texts
from right to left, and what the user set for all apps. Each pull request tells the size of a small app
since then (ADR-0155).

The library also runs from the APK since 2026-12-22 (`android:extractNativeLibs="false"`). The
manifest did not say so, and the system copied it out when installing: `examples/mail` took 5.8 MB
of the phone's storage and takes the 2.7 MB of its APK.

## Against other toolkits

The app of xplat-benchmarks in each, as the suite builds it, on 2026-12-22. The parts of an APK are
compressed or not as its maker chose, so the last column has all of them unpacked and then
compressed alike:

| | APK, bytes | Unpacked, then `xz` |
| --- | ---: | ---: |
| Views, with Kotlin | 2,034,992 | 1,424,036 |
| Aratu | 2,761,232 | 1,053,460 |
| Compose | 6,532,979 | 4,512,660 |
| NitroUI, in React Native | 26,852,949 | 9,103,812 |

The suite shrinks none of its Java (R8), which would leave less of Views' and Compose's. Views come
with the system: the inbox of `bench/android/views-mail`, in plain Java, is an APK of 20,907 bytes.
An app in Aratu starts at some 2.6 MB, and 1 MB to download, before it has anything of its own.

## What was built for size, and what was not

`zeno`, `skrifa` and `swash` draw a glyph once, before it stays in the atlas, and the JNI crates run
when a field is edited. On an M4, medians of fifteen in each of three interleaved runs, over the
README and three lines in five sizes:

| | Shaping, ms | Drawing glyphs, ms |
| --- | ---: | ---: |
| All for speed | 2.25, 2.17, 2.23 | 1.51, 1.41, 1.50 |
| The three and `read-fonts` for size | 2.54, 2.64, 2.56 | 1.37, 1.47, 1.35 |
| `harfrust` and `cosmic-text` for size | 2.37, 2.36, 2.42 | 1.43, 1.44, 1.43 |

So `read-fonts`, which shaping reads every font through, stays built for speed, and so did the two
that shape, for another 132 KB, until words were kept after they were shaped. The image decoders
were left as they are without measuring them.

The time to start did not change: in turns, thirty starts each, the smaller library was the slower
one under one package name and the faster one under the other, on an emulator that was busy.

On 2026-12-22 everything was tried for size again, with the scenarios of xplat-benchmarks and lists,
labels and typing run without a window, in CPU cycles of an M4 (geometric mean of 15):

| | Bytes | Cycles |
| --- | ---: | ---: |
| As it was that morning, with the rasterizer | 2,867,104 | 1.000 |
| Every dependency for size but the ones that work in each frame | 2,820,328 | 1.002 |
| The same, and functions inlined less when linking (`-inline-threshold=50`) | 2,730,896 | 1.024 |
| The crates of each frame for speed, the rest and the link for size | 2,617,400 | 1.061 |

With fat LTO the level of the last crate decides how the whole is inlined and vectorized. Once
cosmic-text left, two crates for size gave what the whole list of dependencies gave.

## What the rest is

2.5 MB of code. Before these steps: `harfrust` 336 KB, `zeno` 278, `core` 271, `aratu-ui` 220,
`skrifa` 206, `read-fonts` 133, `std` 125, `aratu-shell` 112, `zune-jpeg` 95, `cosmic-text` 81,
`jni` 76, `aratu-text` 60, `taffy` 56. Another 370 KB are tables, 73 of them the Unicode data of
`harfrust`, and 200 KB are what unwinds the stack for a crash report.
