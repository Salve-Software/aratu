# An inbox against Views, on the Android emulator

**Date:** 2026-12-21.

The inbox of `examples/mail`, 1,000 rows of 88 points, against `bench/android/views-mail`: a
`ListView` that reuses its rows. A row is one `ViewGroup` with five `TextView`s, measured and laid
out by hand, whose round face, dot and line are drawn on its canvas.

A signal, not a verdict: an emulator, no phone. Its Vulkan goes through a driver that hands every
call to the Mac.

## Conditions

- **machine:** Apple M4 (`Mac16,1`), macOS 26.6.2, AC power
- **device:** Android 17 emulator, `Pixel_10`, 4 processors
- **builds:** Aratu with the `ship` profile; the native arm with `javac` and `d8 --release`
- **command:** `python3 bench/android/run.py --reps 5 --seconds 10`; medians, with the range
- **what runs:** each app throws its own list at 3,000 points a second, down and back up, every 4 s,
  with `ListView.fling` and `aratu_ui::fling`
- **CPU** comes from `/proc/<pid>/stat` over 10 s that start 1.5 s after the activity. **Start** is
  the `TotalTime` of `am start -W`, up to the first frame drawn. **Memory** is `TOTAL PSS`.

## Results

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 473 (408 to 733) | 704 (573 to 844) |
| Process CPU, ms a second | 155 (151 to 161) | 234 (223 to 239) |
| SurfaceFlinger CPU, ms a second | 44 (37 to 53) | 70 (67 to 85) |
| Memory, PSS, MB | 32.2 (32.1 to 32.2) | 15.6 (15.5 to 15.6) |
| APK, MB | 6.84 (6.84 to 6.84) | 0.02 (0.02 to 0.02) |

## Reading them

Aratu starts sooner and spends a third less CPU, in its process and in SurfaceFlinger. Its frames of
a fling are drawn by a thread that needs nothing from the app (ADR-0037), and the app only mounts
rows (ADR-0036). On the emulator both miss refreshes: the host's GPU sets the pace.

It takes twice the memory. Views use code, fonts and a renderer that every app on the device shares,
and Aratu brings its own. Traced through the start, the process has 12 MB of PSS before the GPU, 27
once the pipelines are made and 36 after the first frame, in the `release` profile. On the Mac the
same renderer, wgpu, peaks at 143 MB in `examples/feed` where the crate's own Metal backend peaks at
92, so a Vulkan backend of our own is the way to bring it down. wgpu's memory-saving allocator
changed nothing.

The APK holds the framework, where the native one holds 13 KB of code for the framework on the
device.
