# Performance

Performance is the criterion for every decision in Aratu. When two options tie on everything but
that, the faster one wins; when the faster one costs clarity, it wins all the same and the ADR
explains why.

## A frame has 8.33 ms

The goal is 120 Hz on every platform (ADR-0075), and a frame that takes longer is a defect.

- **Android:** start the emulator with `-no-snapshot -vsync-rate 120 -gpu host`. Without them it
  shows 60 Hz, and with no window it draws on the processor (`-gpu auto` picks lavapipe). For a
  comparison let every app have the 120 Hz: `adb shell settings put system min_refresh_rate 120`.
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

## Hot path rules

- **The cost of a frame follows the size of the change, not the size of the scene.** Changing one
  quad must not re-upload the column. Lock it in with a test that counts bytes (`tests.md`).
- **Idle screen, zero work.** No frame is drawn without a change in the scene or a request from the
  app.
- **No per-frame allocation.** No `Vec::new()`, `format!` or `Box` inside `sync`, `render` or the
  event loop in steady state.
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
