# Builds guided by a profile, and the order of functions

**Date:** 2026-12-23
**Machine:** MacBook M4, macOS 26.6.2, Rust 1.95 (LLVM 22), NDK 27.1. Android 17 emulator, iOS 27.0
simulator.
**Outcome:** none of it was adopted.

A profile tells the compiler which functions run and how often (`-Cprofile-generate`, then
`-Cprofile-use`). Browsers and compilers ship built this way. Could Aratu bring a profile of its own
hot paths, so that every app gets the gain?

## Speed

The screens of xplat-benchmarks, size L, mounted with no window in a loop, against the same build
without a profile (geometric mean of seven):

| Where the profile comes from, and where it is used | Time |
| --- | ---: |
| macOS, and macOS | 0.82 |
| macOS, and the iOS simulator, with crates named alike in both | 0.91 |
| The same, after 120 ms of rest | 0.98 |

A profile finds a function by its name, which has a hash of its types. The standard library is
another one for each target and each version of Rust, and so are those hashes: of 215 functions that
the profile knew in the macOS program, 45 had the same name in the other. A profile that Aratu
brings would fit a few of them, until the next version of Rust.

One made from the app itself, on the same device, fits all. It costs the developer a step before
each release, and it costs size.

## Size and memory on Android

`examples/mail`, thrown for 5 s, with a profile of the same on the same emulator. Medians of six
starts each, in turns:

| | Start, ms | Memory, PSS, MB | Of it, the APK | APK, MB |
| --- | ---: | ---: | ---: | ---: |
| As it is | 76 | 20.0 | 2.7 | 2.90 |
| The functions that run, side by side | 82 | 19.7 | 2.4 | 2.90 |
| Guided | 75 | 20.4 | 2.9 | 3.22 |
| Guided, and what did not run left as it was | 86 | 20.5 | 3.1 | 3.44 |

The starts vary by 10 ms from one run to the next. In an earlier run the ordered one was the faster,
75 against 85. The system maps 64 KB around each page that is used, and functions that run take 0.8
of the 2.3 MB of code, large ones as a whole although a small part of them runs.

What the profiles showed was then changed by hand, for every app. An element was copied six times on
its way to the columns: handed over by reference, the same screens take 0.91 of the time. Each label
was read to find that it is far from sight: with where they are in a column of its own, 0.93 of what
was left when the caches are empty.

`classes.dex` stored without compression, for the system to map it, moves 0.1 MB from private to
clean memory, adds 48 KB to the APK and changes neither the total nor the start.
