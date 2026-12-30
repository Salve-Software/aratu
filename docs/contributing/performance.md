# Performance

Performance is the criterion for every decision in Aratu. When two options tie on everything but
that, the faster one wins; when the faster one costs clarity, it wins all the same and the ADR
explains why.

## A frame has 8.33 ms

The goal is 120 Hz on every platform (ADR-0075), and a frame that takes longer is a defect.

- **Android:** start the emulator with `-no-snapshot -vsync-rate 120 -gpu host`. Without them it
  shows 60 Hz, and with no window it draws on the processor (`-gpu auto` picks lavapipe). For a
  comparison let every app have the 120 Hz: `adb shell settings put system min_refresh_rate 120`. Keep each of its
  processors busy with `chrt -i 0 sh -c 'while :; do :; done'`, or macOS runs it on its slow cores after a pause: the
  same build then took twice as long as itself.
- **iOS:** the simulator only shows 60 Hz, so the work of the frame is what counts there.
- **After a rest.** An app wakes a processor that is asleep, and the same frame takes three to four
  times as long as in a loop. Leave 100 ms between two samples.

## No claim without a measurement

"Faster", "beats native" and "no cost" only exist with a number. Every published number has a
device, OS, build, date and command, and lives in `docs/benchmarks/`.

- **`ship` profile** (`cargo build --profile ship`) for every published number.
- **Physical device** for any phone measurement. Simulator and Mac serve as a signal, and the text
  says so.
- **The native arm is the best native possible.** Cell reuse, Baseline Profile, R8, release. Beating
  badly written native code convinces no one.
- **Publish where we lose.** A table with only wins is advertising.
- **Forward and reverse order**, and the same external meter for every arm.
- **An optimization needs a before and an after**, in the same scenario. Without both numbers, it is
  a guess.
- **Every scenario runs at a small size and at one ten times larger.** A cost that grows with the
  size of the screen, and not with the size of the change, only shows up at the larger one.
- **Process CPU is split into startup and per-frame**, by running 2 frames and then 602. Per-frame
  CPU has a platform floor (`bench/floor.py`); compare against it before optimizing.

## A frame does not get dearer unseen

Each pull request is compared with the commit that it began from: the instructions of a frame of the screens in
`bench/frames`, alone and with the painter of Android, and the size of a small app (ADR-0155). Only what the change can
make dearer is counted, a comment tells what did become so, and a version is counted in full, against the last one
(ADR-0166).

- **Before a push:** `python3 -B scripts/cost.py frames develop`, two minutes on a Mac. With a part of a name, as in
  `frames develop scrolls`, only those screens are counted, and with that of a crate, as in `frames develop
  aratu-charts`, only those that it has.
- **With nothing in the caches**, as after a rest: `python3 -B scripts/cost.py cold develop`, on a Mac. It tells cycles,
  which move by up to 10% by themselves, so nobody has to pass it. On the day it was written a text that went along
  with its element read six parts of the memory. No instruction told that, and it was 28% of the cycles of 100 tiles
  that come among 2,500.
- **It fails** past 3% for one screen, 1% for the mean of all, and 0.5% for the app. A build with other code in it moves
  a screen by up to 2.6% by itself.
- **If the work is worth it**, a commit says so in its body: `Costs: a text looks for links`. The time that somebody
  took to find out whether it has to cost that comes before.
- **A feature with frames of its own gets a screen there**, at a small size and at one ten times larger. The first
  charts and maps had theirs a day late, and a chart of a thousand names took 31 million instructions for each value.

## Hot path rules

- **The cost of a frame follows the size of the change, not the size of the scene.** Changing one
  quad must not re-upload the column. Lock it in with a test that counts bytes (`tests.md`).
- **Idle screen, zero work.** No frame is drawn without a change in the scene or a request from the
  app.
- **No per-frame allocation.** No `Vec::new()`, `format!` or `Box` inside `sync`, `render` or the
  event loop in steady state.
- **Nothing is looked for among all, for each of all.** A thousand names compared with each other are half a million
  comparisons. A table finds each at once.
- **What reads or paints something comes with the element that shows it**, by a function in its description, if it is
  some 10 KB or more and seldom runs. The host names none of it, or every app has it (ADR-0154).
- **No per-element object.** An element is an index into columns. No `Box<dyn Trait>`, `Rc` or `Arc`
  per node.
- **No closure that captures `self` in functions that call each other in a circle**, as those of the
  layout do. LLVM then takes it that any call may change what `self` holds, in all of them. One
  `unwrap_or_else(|| self.measure())`, in a function that did not even run, made a layout 9% slower.
  `cargo rustc -p <crate> --release -- --emit=llvm-ir` tells it: `self` has to be `readonly` there.
- **What only looks at the host reads it.** In `aratu-ui`, `with` ends the rest of the host, and the
  next flush goes through everything; `read` does not (ADR-0116).
- **One draw call per layer.** GPU state changes between layers, never between quads.
- **Shaders ready before the first frame.** A pipeline is never created during a frame.
- **Moving many at once is a uniform.** Scroll, pan and group transforms change the layer offset,
  not each rect.

## Before optimizing

1. Measure in the benchmark scenario, not in a made-up microbenchmark.
2. Find the stage that dominates (`update`, `upload`, `encode`, `present` in the shell report).
3. Change one thing. Measure again. Record both numbers in the commit or in the ADR.
