# The first build of a new app, and the build after a change

**Date:** 2026-12-27
**Machine:** MacBook M4 (4 fast and 6 slow cores), macOS 26.6.2, Rust 1.95.

Whoever begins an app waits for the compiler: the first `cargo test` of a project that `aratu new`
made took 66 s on this Mac at rest (`docs/ROADMAP.md`, phase 16). Where does that go, and how much
of it is needed?

## Method

A wrapper of `rustc` writes down what each compilation took: the instructions of its process, the
time of the processor with the linker in it, and how much was done when its metadata was there,
which is all that the next crate waits for. Other builds ran on the Mac all the time, so the clock
says little, and the time of the processor is longer than at rest. The instructions are the same in
each run, by 2%. Cargo had three jobs.

The longest path is worked out from the graph of the units (`cargo build --unit-graph`) and those
instructions.

## Where the first build went

The first `cargo test` of a new project, in billion instructions and seconds of the processor:

| | Compilations | Instructions | Seconds |
| --- | ---: | ---: | ---: |
| Only run in the compiler: macros, `naga`, build scripts | 47 | 992 | 272 |
| The crates of Aratu | 17 | 852 | 240 |
| `read-fonts` and `harfrust` | 5 | 297 | 87 |
| The bindings of Apple's systems | 12 | 260 | 69 |
| Other crates | 33 | 115 | 29 |
| The app | 3 | 17 | 6 |
| All | 117 | 2,532 | 702 |

The largest crates were `aratu-ui` (343), `syn` in two versions (228), `naga` (223), `read-fonts`
(186), `objc2-foundation` (128), `aratu-metal` (112), `harfrust` (107), and the macros
`zerocopy-derive` (94) and `serde_derive` (84).

The crates that only run in the compiler were optimized like the framework. And they were on the
longest path, for the shaders of `aratu-metal` were translated by `naga` as the app was built:

> `syn` 2, `zerocopy-derive`, `zerocopy`, `half`, `naga`, the build script of `aratu-metal`,
> `aratu-metal`, `aratu-shell`, `aratu-ui`

By that graph ten cores take 50 s for all of it if nothing else runs, where 66 s were measured: six
of the ten are the slow ones.

## After (ADR-0125)

| | Compilations | Instructions | Seconds |
| --- | ---: | ---: | ---: |
| Only run in the compiler: macros, `naga`, build scripts | 47 | 175 | 49 |
| The crates of Aratu | 17 | 753 | 217 |
| `read-fonts` and `harfrust` | 5 | 292 | 84 |
| The bindings of Apple's systems | 12 | 124 | 32 |
| Other crates | 37 | 116 | 30 |
| The app | 1 | 6 | 2 |
| All | 119 | 1,466 | 414 |

106 of these were measured in one build, and 13 that are the same in it in another. Some small
crates are compiled twice now, once for the compiler and once for the app.

The longest path is `syn` 3, `bytemuck_derive`, `bytemuck`, `font-types`, `read-fonts`, `harfrust`,
`aratu-text` and `aratu-ui`. Ten cores take 27 s by the graph, and took 50. If the clock keeps the
same distance to it as before, that is some 36 s in place of 66. **It was not measured at rest**,
and the goal of 30 s may be missed by the very first project.

The first `cargo check`, for who begins with it, takes 391 billion instructions and 109 s
of the processor. Before it comes to 1,271 and 347: what a first test builds for the compiler and a
check after it, added up. For the build after, that sum is right by 1%. A check after a first `cargo
test` takes 212, and took 279.

What `aratu run ios` builds first, the app with the framework as a library of its own, comes to
1,473 billion instructions in place of 2,480, if each crate takes what it took for the Mac. The one
such sum that I could compare with a build was right by 0.3%.

The next project begins with those crates. `aratu new` took 1.2 s to make one and to copy the crates
of the last, 390 MB that take no room on the disk. Its first `cargo test` compiled one crate,
itself: 6 billion instructions and 2.6 s of the processor.

## With the shaders translated before (ADR-0060, version 1.1)

`naga` and 19 crates more are gone, and 13 are compiled once and not twice:

| | With `naga` | Without |
| --- | ---: | ---: |
| First `cargo test`, compilations | 119 | 86 |
| The same, billion instructions | 1,466 | 1,339 |
| The same, seconds of the processor | 414 | 378 |
| First `cargo check`, billion instructions | 391 | 266 |
| First build of `aratu run ios`, billion instructions | 1,473 | 1,346 |
| First `cargo test` by the graph, ten cores | 27 | 27 |
| The same, three cores | 83 | 76 |

The build for iOS without `naga` was measured: 89 compilations and 372 s of the processor. The check
without it is added up as above.

## The build after a change

One line changes in an app of 800 lines (`Harbors`, of `bench/agents`), then `cargo test
--no-run`, the least of several runs, in seconds of the processor:

| | Before | After |
| --- | ---: | ---: |
| The library with its tests | 1.62 | 1.07 |
| The library by itself, for `main.rs` | 0.79 | |
| An empty test of `main.rs` | 0.74 | |
| All, with cargo | 3.42 | 1.27 |
| `rustdoc`, which looks for examples when the tests run | 0.29 | |
| The same for the starter, all | 2.72 | 1.19 |
| `cargo check` | 0.47 | |

Before and after in turns, four rounds, medians in seconds, with a load of 50 to 60:

| | Before | After |
| --- | ---: | ---: |
| `cargo test --no-run`, processor | 3.2 | 1.4 |
| The same by the clock | 3.9 | 3.2 |
| `cargo test`, which runs the tests too, processor | 7.1 | 5.1 |
| The same by the clock | 16.8 | 12.7 |

The library that `aratu run ios` builds and sends after each save takes 0.80 s of the processor in
place of 1.16 for the same app, and 0.93 s by the clock in place of 1.28. There it is the number of
parts alone.

**The clock gains less than the processor.** What is gone ran beside the part that stays, if there
were cores for it: the least of the four by the clock was 2.6 before and 2.7 after for `--no-run`.

What the compiler does in that second, for the library with its tests, before (1.6 s by the clock,
on a busy Mac): the linker 0.55 s, code 0.38, the folder for incremental builds 0.2, macros 0.07,
and types, borrows, names and the rest 0.4. So it is the linker, and the number of files: with 64
parts in place of 256 the same build takes 1.08 s by the clock, and 1.35 without. In an app of 4,600
lines, eight copies of that one, it takes 1.80 s with 64 parts, 1.85 with 128 and 2.06 with 256.
With 16 it takes longer than with 256, as each part is large then.

## The frames of an app in development

`examples/mail`, driven without a window as the app of a new project, so that the framework is built
by the profile of the template. Million instructions, the least of three runs:

| | Before | After | With `lto = "off"` | Framework at level 0 |
| --- | ---: | ---: | ---: | ---: |
| Opens the inbox | 58.4 | 60.2 | 80.5 | 549 |
| A frame of a drag, the dearest of 120 | 0.51 | 0.51 | 0.70 | 4.9 |
| Opens a message | 11.6 | 11.4 | 17.7 | 136 |
| Draws a whole screen with the processor | 67.6 | 65.3 | 112.4 | 571 |
| Types a letter, the dearest of 40 | 0.08 | 0.09 | 0.11 | 0.6 |

An M4 does 8 to 10 thousand million a second there, so a frame has room for some 70 million.

## What was tried

| `aratu-vector` | Billion instructions |
| --- | ---: |
| Level 3, as it is | 31.2 |
| Level 2 | 29.8 |
| Level 1 | 26.3 |
| Level `s` | 27.3 |
| Level 3 with `lto = "off"` | 20.9 |
| The same without overflow checks | 20.6 |
| Level 3 in 4 parts and not 16 | 28.9 |
| Level 0 | 7.2 |

With `lto = "off"` the first build took 325 billion instructions less. Ten cores would save 2 s of
27 by the graph, for the longest path is mostly types.

## By the clock

Measured afterwards, one after the other, with no other build on the Mac. A browser and the window
server took some three of the ten cores all the time. The project is made in a new folder, with no
last project to begin from (`cargo test --timings`):

| First `cargo test` of a new project | Seconds by the clock | Seconds of the processor |
| --- | ---: | ---: |
| Before (`6ca1ad5f`) | 128 | 613 |
| Now (`9a4e03eb`), two runs | 77, 78 | 352, 358 |
| The second project, now | 3.7 | 2.5 |
| The same after a change of one line, without running it, now | 0.6 | 1.0 |

The 66 s of the roadmap were measured on another day, with more cores free. **So the first project
takes 40% less, and the goal of 30 s is missed.**

`aratu-ui` begins after 42 s and takes 34, the last ten of them alone. What it needs of all others
is there after 24 s, but for `aratu-text`, which waits for the types of `harfrust` (6 s) and those
for `read-fonts` (19 s). Of the time of `aratu-ui` 13 s are types, borrows and metadata, and 17 are
the optimizer, 12.5 of them the one that looks across the parts of a crate.

## What this does not say

- **How long it takes with ten free cores.** Other builds were running while most of the tables were
  made, with loads of 20 to 97, and the browser was there for the last one.
- What it takes on another computer. With fewer cores the sum counts and not the path: three cores
  take 139 s by the graph before, and 83 after.
- One run of each first build. The same call of `rustc` took up to 2% more or less instructions.
