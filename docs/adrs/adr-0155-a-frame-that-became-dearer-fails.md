# ADR-0155: A Frame That Became Dearer Fails

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.4

---

## Context

The tests count what a frame sends to be drawn: bytes, layers, pixels. None of them counted the work of the processor.
In the five days after 2026-12-24 some 1,100 commits went in. Each was measured by itself where it seemed to matter,
and together they had made one screen up to 39% dearer (`docs/benchmarks/2026-12-29-five-days-later.md`). Nobody saw it
until somebody counted. The library of an app had become a third larger in the same days (ADR-0154).

Time cannot be compared in the CI. The machines of GitHub are of several kinds and share their processors with others,
and what a frame gained or lost here was 0.1 to 3 µs.

## Decision

### Instructions, counted by Valgrind on Linux

`bench/frames` opens 28 screens without a window, each at two sizes, and goes through their frames. It tells Callgrind
where the frames begin and where they end, by the sequences of instructions that Valgrind takes for a request. On a Mac
the same program asks the system for the count of the process, so that a change can be tried before it is pushed.

Three runs of one program differed by less than 0.01% in 57 of 84 counts, and by 0.16% at most, but for four
instructions of a frame that has a thousand (Valgrind 3.24, Linux on ARM). All of it took 28 seconds.

It runs on x86, though phones are ARM. Valgrind takes `fmaxnm` for `fmax`, as its source says, and the first of them is
what `f32::max` is there. The two differ where one side is no number, which is how the layout writes a size that is not
given. With these four places of Valgrind corrected its counts for ARM were right, and that is how it was tried.

### The screens that matter, at two sizes

A list that scrolls, a letter that is typed, a text or a color that changes beside thousands of boxes, the first frame,
a chart that a finger reads, and a map that moves and comes closer. Each is counted at a small size and at one ten times
larger, by itself and with the painter of Android, which draws into memory there.

Four were added once the first count was done: a page of cards that closes, that gets another style or another width,
and that gets more cards. The suite for phones has such screens, and a count of them showed that closing one had come to
cost 18 to 31% more in the same five days.

### Against the commit that a branch began from

`scripts/cost.py` builds the same program twice: with the framework of that commit, and with that of the branch. Both
run on the same machine, one after the other. No number is kept from one day to the next, as a new image of the machine
has other fonts and another C library. The table has the screens that changed most first.

### Built as an app is shipped (version 1.2)

The program was a release build at first, which the compiler optimizes a crate at a time, and an app is shipped as one
piece. A branch that adds Lottie files showed what comes of that. In three screens that have nothing of it the release
build took 3.5 to 4.8% more: a letter in a field, one in a long text, and the first frame of a text. In the build that
is shipped they took 1.6% and 0.1% more, and 1.2% less. Both sides are built with `ship` now, and all of it still takes
two minutes on a Mac.

### Large blocks from the system (version 1.3)

A branch that did less for the first frame of a chart failed with 17.4% more. The canvas of the chart takes 2.7 MB that
have to be empty. When they come from the system they are. When they are a block that was used before, the C library
empties it with the instructions of the program: 906,000 in this frame, and 266,000 before the branch. Which of the two
it is depends on all that was asked for earlier, since glibc raises its limit for large blocks as it goes.

The limit is set for both sides now, so that each block above 128 KB comes from the system. The same frame has 13.0%
less then. For four other screens the two ways are 1.2 to 2.2% apart, and for the rest less than 0.7%.

### Twice, if in doubt (version 1.4)

On the machines of GitHub the same program moves some painted screens by 1.5% from one run to the next, up or down. A
branch failed with 3.0% for a letter in a field, where the very same code had taken 1.5% more the day before. Which of
the numbers a run finds is not known: on an emulator for ARM they were the same each time, also with the clock moved.
So a screen that seems to cost 1% more is counted again on both sides, and the least of the two counts is taken.

### Past 3% for one screen, and 1% for all

Eleven commits that follow each other were counted, none of which was about a frame. From one to the next 99 of 100
counts moved by less than 2.4%, the one that moved most by 2.6%, and the mean of all screens by up to 0.7%. The compiler
puts functions into others as it sees fit, and code elsewhere changes that. So one screen may cost 3% more, and the
mean 1%, which is where many small additions show.

### A commit may say why

Some work is worth what it costs. Then a commit of the branch says so, and the check passes:

    Costs: a text looks for links

### The size of a small app in the same table

`examples/starter` is what `aratu new` makes. It is built for each phone as it ships, before and after, and may grow by
0.5%, which is some 20 KB. For iPhones that is the build of the simulator, as one for a phone has to be signed.

## Alternatives Considered

- **Time, with many repetitions.** No machine of a CI tells a tenth of a microsecond.
- **`perf stat` on Linux.** The machines of GitHub are virtual, and give a guest no counters of the processor.
- **Limits written in the tests**, as those for bytes. Each change of the compiler would move them, and somebody would
  raise them without asking why.
- **A limit for each screen from how it moved before**, as rustc has. It needs the numbers of many commits to be kept.
- **Gungraun**, which has all of this for Rust. It brings a program of its own to install and macros for the cases, and
  counts functions that run once. Here a screen opens once and a hundred of its frames count. Two requests do.

## Consequences

### Positive

- What costs more is known while the one who wrote it still knows why.
- The same command tells it before a push, in two minutes on a Mac.
- On its first day the counts of charts and maps showed three faults that no test had seen, as they were right and
  only slow (ADR-0140, version 1.1).

### Negative

- **An instruction is not a nanosecond.** Work that waits for memory costs more than it counts, and what the GPU or the
  system does is not there, such as to empty a large block. Before each stable version the suites on the phones have to
  run (`docs/ROADMAP.md`). `scripts/cost.py cold` tells the cycles of frames that find nothing in the caches, on a Mac.
  They move by up to 10% by themselves, which is too much for a limit.
- **2% in one screen pass**, and are only seen in the table.
- A frame of Core Animation is only counted on a Mac, and not in the CI.
- Three more machines for each pull request, which run beside the others.
- From one machine of GitHub to the next, the same frames differ by 0.003% in the middle screen and by 1% in the one
  that differs most, a chart of 1,000 values. Both sides of a table come from one machine.

## Prior Art

- SQLite, [Measuring and Reducing CPU Usage in SQLite](https://sqlite.org/cpu.html): measured with cachegrind, as its
  answers are "repeatable to 7 or more significant digits", while the time that a program takes is not.
- rustc-perf, [Comparison Analysis](https://github.com/rust-lang/rustc-perf/blob/master/docs/comparison-analysis.md):
  two artifacts compared case by case, and a limit for each case from how it moved in the past.
- Valgrind, [Callgrind](https://valgrind.org/docs/manual/cl-manual.html): the requests by which a program zeroes the
  counters and names what was counted.
- [Gungraun](https://github.com/gungraun/gungraun): benchmarks of Rust under Valgrind that run once each.
- Linux, [mallopt(3)](https://man7.org/linux/man-pages/man3/mallopt.3.html): "Nowadays, glibc uses a dynamic mmap
  threshold by default", which is raised to the size of what is freed, and stays where it is once it was set.

## References

- [ADR-0075](adr-0075-the-displays-highest-rate-while-something-moves.md),
  [ADR-0140](adr-0140-a-map-of-tiles.md), [ADR-0154](adr-0154-an-app-has-only-what-it-shows.md)
- `bench/frames`, `scripts/cost.py`, `.github/workflows/check.yml`
