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

## What was built for size, and what was not

`zeno`, `skrifa` and `swash` draw a glyph once, before it stays in the atlas, and the JNI crates run
when a field is edited. On an M4, medians of fifteen in each of three interleaved runs, over the
README and three lines in five sizes:

| | Shaping, ms | Drawing glyphs, ms |
| --- | ---: | ---: |
| All for speed | 2.25, 2.17, 2.23 | 1.51, 1.41, 1.50 |
| The three and `read-fonts` for size | 2.54, 2.64, 2.56 | 1.37, 1.47, 1.35 |
| `harfrust` and `cosmic-text` for size | 2.37, 2.36, 2.42 | 1.43, 1.44, 1.43 |

So `read-fonts`, which shaping reads every font through, stays built for speed, and so do the two
that shape, for another 132 KB. The image decoders were left as they are without measuring them.

The time to start did not change: in turns, thirty starts each, the smaller library was the slower
one under one package name and the faster one under the other, on an emulator that was busy.

## What the rest is

2.5 MB of code. Before these steps: `harfrust` 336 KB, `zeno` 278, `core` 271, `aratu-ui` 220,
`skrifa` 206, `read-fonts` 133, `std` 125, `aratu-shell` 112, `zune-jpeg` 95, `cosmic-text` 81, `jni`
76, `aratu-text` 60, `taffy` 56. Another 370 KB are tables, 73 of them the Unicode data of
`harfrust`, and 200 KB are what unwinds the stack for a crash report.
