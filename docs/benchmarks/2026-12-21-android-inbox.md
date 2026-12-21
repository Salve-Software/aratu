# An inbox against Views, on the Android emulator

**Date:** 2026-12-21.

The inbox of `examples/mail`, 1,000 rows of 88 points, against `bench/android/views-mail`: a
`ListView` that reuses its rows. A row is one `ViewGroup` with five `TextView`s, measured and laid
out by hand, whose round face, dot and line are drawn on its canvas.

Aratu draws with its own Vulkan backend (ADR-0039). The first run of the day, with wgpu, is at the
end.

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
- **frames shown** come from SurfaceFlinger's own count (`--timestats`) over the same 10 s

## Results

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 544 (479 to 738) | 719 (687 to 906) |
| Frames shown, a second | 9.4 (9.0 to 9.8) | 13.6 (12.5 to 13.9) |
| Process CPU, ms a frame | 4.3 (3.5 to 4.8) | 17.4 (17.1 to 18.7) |
| Process CPU, ms a second | 41 (35 to 44) | 237 (233 to 239) |
| SurfaceFlinger CPU, ms a second | 74 (71 to 96) | 101 (92 to 107) |
| Memory, PSS, MB | 26.6 (26.5 to 26.6) | 16.2 (16.2 to 16.3) |
| APK, MB | 3.36 (3.36 to 3.36) | 0.02 (0.02 to 0.02) |

## Reading them

**CPU.** A frame of Aratu's takes a quarter of the CPU. A thread that needs nothing from the app
draws it (ADR-0037), and the app wakes only to mount rows (ADR-0036). Most of what is left is the
emulator's driver waiting for the host. Sampled apart, 2.4% was in the app's own library.

**Frames.** Both show one every 26 to 27 ms while they move, in the median, since the host's GPU
sets the pace. A throw takes 1.2 to 1.3 s in both. `ListView` shows more frames because its scroll
bar fades after each throw, 12 of them in 0.3 s, where Aratu's stays. A second of the run is
therefore not the same work for both, and a frame is the unit to compare.

**Memory.** Aratu takes 10 MB more. The heap of the process, traced from the start with `heapprofd`,
held 21.6 MB: 1.26 of Aratu and the app together, 10.8 of the emulator's Vulkan driver and 8.9 of
its OpenGL one, which every app has. The first keeps a pipe of 4.7 MB to the host for each thread
that calls it. What a phone's driver takes instead is not known yet.

**APK.** It holds the framework, where the native one holds 13 KB of code for the framework on the
device.

## Against wgpu

The same day, before the backend of its own, five runs like the ones above gave Aratu 473 ms of
start, 155 ms of process CPU a second, 44 of SurfaceFlinger, 32.2 MB and an APK of 6.84 MB, against
704, 234, 70, 15.6 and 0.02 for Views. The device was busier later on, for both arms, so the two
backends were also run in turns: five runs of 8 s each.

| Measure | wgpu | Vulkan by hand |
| --- | ---: | ---: |
| Process CPU, ms a second | 194 (191 to 207) | 51 (47 to 64) |
| SurfaceFlinger CPU, ms a second | 88 (63 to 97) | 89 (82 to 126) |
| Memory, PSS, MB | 41.9 (41.9 to 42.1) | 33.3 (33.2 to 33.4) |
| Start, ms, 32 of each | 728 (465 to 1,004) | 712 (462 to 1,330) |
