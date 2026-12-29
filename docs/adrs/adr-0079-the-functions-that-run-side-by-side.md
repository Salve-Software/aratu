# ADR-0079: The functions that run, side by side in the library

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.1

---

## Context

The library of a small app has 3.1 MB, of which 2.4 are code. The system maps code in parts of 64 KB
around what runs, from the disk the first time. The linker leaves the functions in the order of the
crates, so those that an app starts with are everywhere: `examples/mail` runs 1 MB of functions as
it opens and scrolls, and had all of the 37 parts in memory. An app in Views has none of it, for its
code is the system's.

## Decision

**`aratu build` links the functions that run first, in the order they first did.** The list is in
the repository, `crates/aratu-cli/src/order/android.txt`, and is the same for every app.

**The tool is the linker.** Cargo runs `aratu` in place of `clang`. It reads the names in the
objects, sorts them by the list, and runs `clang` with `--symbol-ordering-file`. The objects have
been through the link-time optimizer by then, so the names are those of the library, and nothing is
built twice.

**A function has the same name in every app.** Release builds use the `v0` names of Rust, which have
the types a function was made for. The hash of each crate is left out, and an argument with a type
of an app counts as any type: `aratu_ui::list::rows::<*>` is found whatever the rows are.

**The list has three parts:** what one app ran to start and scroll, then a place for the functions
of the app itself, and then what seven other examples ran, with touches and typing.

**`scripts/order/find.py` makes the list** on the emulator, in two ways:

- LLVM's coverage calls a function of ours at the start of each function (`functions.c`).
- The compiler makes other functions without those calls, and does not add them to the standard
  library. So the app is also built as for release, with every page of its code closed (`pages.c`).
  What opens a page past the ordered ones was missed, and is added. Three rounds find nearly all.

## Alternatives Considered

- **A profile for the compiler (PGO)**, which orders functions and also makes the hot ones faster.
  The names in it have the hashes of the crates, which change with the version of the compiler and
  of the dependencies. It is worth trying for the speed.
- **Telling the system to forget the code after the start** (`MADV_DONTNEED`). The number gets
  smaller, and each part is mapped again when it runs. The reads from the disk stay.
- **Linking twice**, the first time to learn the names. The optimizer would run twice, for 20 s.
- **Smaller code for more crates.** 9% smaller for 6% more cycles
  (`docs/benchmarks/2026-12-21-library-size.md`).

## Consequences

`examples/mail` thrown for 6 s on the Android 17 emulator, `ship`, PSS in KB:

| | As it was | In order | Views |
| --- | ---: | ---: | ---: |
| The APK, right after installing | 2,921 | 1,857 | 85 |
| All, right after installing, medians of 3 in turns | 18,449 | 17,289 | 17,845 |
| The APK, after a boot, median of 3 | 2,850 | 1,781 | 50 |
| All, after a boot, median of 3 | 17,990 | 16,810 | 17,520 |

- **1.1 MB less, which is what puts Aratu below Views.** 1,280 KB of the code are in memory where
  all of the 2,368 were. The library is as large as before, and the build takes as long.
- **Whether a start is quicker is not known.** The first after a boot took 137, 106 and 82 ms as it
  was, and 80, 84 and 123 in order. The disk of the emulator is that of the Mac; one of a phone is
  slower.
- **The list gets old.** A function that has another name now goes back to where the linker had it.
  After five days and 1,100 commits, 409 of the 1,161 functions of the start were gone, and 884 were
  new (version 1.1). The app of the [suite](../benchmarks/2026-12-29-five-days-later.md) had 3,365 KB
  of its package in memory once open, and 2,393 with a list that was made again: 14.6 MB of PSS and
  not 15.6. Its screens were mounted in 5% less time.
- **A check says when.** The list knows how many functions of `examples/starter` it put in order as
  it was made. `scripts/cost.py android` counts them again for each pull request, and fails if a
  tenth is gone (ADR-0155).
- **It is 480 KB of text** in the repository and in the tool.
- Data is not in order: 392 of the 580 KB before the code are in memory too.
- **Only for Android so far.** The linker of Apple takes an order as well (`-order_file`). There a
  page of code does not count as memory of the app, but is read and checked as it starts.
- An incremental installation, which `adb install` makes by itself, maps only the pages that run.
  The figures of `docs/benchmarks/2026-12-21-android-inbox.md` before this day are of such ones.

## Prior Art

- [Order files in Chromium](https://chromium.googlesource.com/chromium/src/+/main/docs/orderfile.md):
  the functions that run first, side by side, so that fewer pages are read from the disk.

## References

- [ADR-0072](adr-0072-packing-for-the-stores-without-their-build-systems.md)
- `crates/aratu-cli/src/order.rs`, `scripts/order/`
