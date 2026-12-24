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
| Start, ms, 24 of each, in turns | 254 (229 to 282) | 252 (218 to 280) |
| Frames shown, a second | 15.0 (12.2 to 15.8) | 17.6 (15.0 to 18.3) |
| Process CPU, ms a frame | 1.9 (1.7 to 4.5) | 13.2 (12.1 to 16.4) |
| Process CPU, ms a second | 29 (25 to 55) | 231 (222 to 245) |
| SurfaceFlinger CPU, ms a second | 83 (62 to 113) | 62 (58 to 99) |
| Memory, PSS, MB | 26.7 (26.7 to 26.8) | 16.3 (16.2 to 16.3) |
| APK, MB | 3.44 (3.44 to 3.44) | 0.02 (0.02 to 0.02) |

The Mac was in use during these runs. The start varied too much in five, so it was measured apart,
in turns; the quartiles are in parentheses. The first figures, 530 against 698 ms, stopped short of
Aratu's first frame: its window told the system it was drawn before it (ADR-0033, version 1.3). The
start measured again once it waited for its frame is the one above, 24 of each, later the same day,
with the Mac less busy. The figures against wgpu below stop short of it the same way.

## Again, without a renderer for views

Later the same day the activity stopped being hardware accelerated (ADR-0030, version 1.4), and its
window said it was drawn only once its first frame was on the screen (ADR-0033, version 1.3). The
same command, five runs of each:

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 274 (236 to 317) | 311 (262 to 589) |
| Frames shown, a second | 15.0 (14.8 to 15.7) | 16.9 (16.7 to 17.3) |
| Process CPU, ms a frame | 1.8 (1.6 to 2.2) | 14.3 (12.8 to 14.4) |
| Process CPU, ms a second | 28 (25 to 33) | 238 (219 to 249) |
| SurfaceFlinger CPU, ms a second | 90 (85 to 95) | 70 (59 to 77) |
| Memory, PSS, MB | 20.2 (20.2 to 20.3) | 15.4 (15.4 to 15.5) |
| APK, MB | 3.09 | 0.02 |

The memory is 6.5 MB less, of which 4.6 the renderer of views and its OpenGL context. The APK lost
the JPEG decoder (ADR-0046). Started apart, 24 of each in turns: 234 ms (215 to 269) against 244
(227 to 335).

## Again, on the GPU of the Mac and at 120 Hz (2026-12-23)

The emulator with `-no-snapshot -vsync-rate 120 -gpu host`, and Aratu asking for the highest rate
while something moves (ADR-0075). Commit `8df487b`, `--reps 5 --seconds 5`:

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 76 (75 to 88) | 78 (76 to 86) |
| Frames shown, a second | 45.0 (44.7 to 45.8) | 23.7 (23.5 to 23.7) |
| Process CPU, ms a frame | 0.7 (0.6 to 0.8) | 2.3 (2.2 to 2.4) |
| Process CPU, ms a second | 32 (26 to 36) | 55 (51 to 57) |
| SurfaceFlinger CPU, ms a second | 30 (30 to 38) | 26 (24 to 28) |
| Memory, PSS, MB | 17.2 (17.1 to 17.3) | 15.8 (15.7 to 15.9) |
| APK, MB | 2.90 | 0.02 |

Where the memory differs, in KB of PSS after 6 s of throws (`dumpsys meminfo`):

| | aratu | views |
| --- | ---: | ---: |
| Heap of native code | 8,368 | 9,218 |
| Libraries of the system | 3,950 | 2,165 |
| The library in the APK | 1,777 | 61 |
| Everything else | 5,458 | 5,722 |

Of the libraries of the system, 2,108 KB are the emulator's Vulkan driver, which no other process
there uses. A phone's is shared with the compositor and the apps that draw with it.

## Again, as surfaces that the system moves (2026-12-23, evening)

The processor draws the screen in tiles and SurfaceFlinger moves them; Vulkan is not loaded
(ADR-0078). Commit `2f8a501`, `--reps 7 --seconds 5`. Two things are measured in another way since
then: the frames are those of the whole screen, for a surface with a buffer of its own shows none
while it moves, and loops of the lowest priority keep the four processors of the emulator busy. A
Mac moves an emulator with little to do to its slow cores, where the app that works less took
longer.

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 108 (95 to 144) | 113 (102 to 230) |
| Frames shown, a second | 43.7 (43.0 to 44.4) | 23.6 (23.4 to 24.0) |
| Process CPU, ms a frame | 0.3 (0.3 to 0.5) | 2.9 (2.7 to 3.6) |
| Process CPU, ms a second | 14 (12 to 22) | 69 (63 to 85) |
| SurfaceFlinger CPU, ms a second | 46 (40 to 73) | 32 (22 to 36) |
| Memory, PSS, MB | 16.1 (16.0 to 16.3) | 16.4 (16.4 to 16.5) |
| APK, MB | 3.01 | 0.02 |

With Vulkan, an hour before and beside Views again, three runs of each: 38 ms of process CPU a
second and 17.9 MB, against 67 and 15.5. The memory of either app changes by 1 MB from one start of
the emulator to the next, and by as much again right after it is installed, when all of its APK is
still in memory, so only what ran in turns can be compared.

A start 20 times in turns: 123 ms (113 to 128) against 130 (122 to 140) for Views. Without the loops
it was 105 against 92.

Where the memory differs, in KB of PSS by file, right after installing, in a build that can be
looked into:

| | aratu | views |
| --- | ---: | ---: |
| Our library | 2,809 | |
| Heap of native code | 9,124 | 9,676 |
| `libhwui.so`, which draws views | 226 | 631 |
| Fonts | 631 | 361 |

4,608 KB of either heap are the pipe of the emulator to the Mac, which any process that draws has. A
phone has none.

## Again, drawn before there is a window (2026-12-24)

Three changes since: the first frame is drawn while the system makes the window (ADR-0033), the
functions that run are side by side in the library (ADR-0079), and what the allocator keeps goes
back at rest. Commit `212165c`, `--reps 7 --seconds 5`, after a boot. Both apps are now installed
with `--no-incremental`. Without it `adb` leaves an APK in a file system of its own, whose pages are
mapped one by one, and the library showed 1.1 MB less than it takes from a store.

| Measure | aratu | views |
| --- | ---: | ---: |
| Start, ms | 87 (72 to 95) | 98 (87 to 121) |
| Frames shown, a second | 44.2 (44.1 to 44.8) | 24.0 (23.8 to 24.0) |
| Process CPU, ms a frame | 0.2 (0.1 to 0.2) | 1.4 (1.2 to 1.4) |
| Process CPU, ms a second | 8 (6 to 10) | 34 (28 to 34) |
| SurfaceFlinger CPU, ms a second | 30 (30 to 34) | 20 (18 to 20) |
| Memory, PSS, MB | 17.0 (16.8 to 17.2) | 17.7 (17.6 to 17.8) |
| APK, MB | 3.03 | 0.02 |

A start 90 times in turns, before the window was drawn ahead, took 123 ms against 136 for Views, and
that change took another 16 ± 4 off it.

A message that opens draws 3.0 million pixels in one frame, and one that closes 3.1. The evening
before they drew 13.5 and 15.8 million in six frames and more, the longest of 15 and 26 ms.

At `64733aa`, later the same morning, with no glyphs kept in a paragraph (ADR-0023, version 1.4),
the same command with `--seconds 5` gave 15.4 (15.3 to 15.6) MB against 15.6 (15.6 to 15.7) for
Views, and a start of 84 (77 to 109) ms against 103 (95 to 114).

## Reading the first run

**CPU.** A frame of Aratu's takes a seventh of the CPU. A thread that needs nothing from the app
draws it (ADR-0037), and the app wakes only to mount rows (ADR-0036). Most of what is left is the
emulator's driver waiting for the host. Sampled apart, 2.4% was in the app's own library.

**Frames.** The host's GPU sets the pace, and a throw takes 1.2 to 1.3 s in both. They do not show
the same number of frames, so a frame is the unit to compare and not a second. The scroll bar of
both fades after each throw. In an earlier run of the day Aratu's stayed, and it showed 9.4 frames a
second against 13.6, at 4.3 ms each against 17.4.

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
