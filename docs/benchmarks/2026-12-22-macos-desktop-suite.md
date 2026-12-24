# The suite nitro-ui-desktop-bench, on macOS

**Date:** 2026-12-22
**Machine:** MacBook M4 (`Mac16,1`), 16 GB, macOS 26.6.2, its display at 120 Hz, AC power, in use
for other things **Suite:** commit `5b1d75f`, the profile `full`

[nitro-ui-desktop-bench](https://github.com/imranbarbhuiya/nitro-ui-desktop-bench) shows the same
list of 100,000 rows and the same 2,000 rows with no list in each framework, and measures them from
another process. `bench/rivals/desktop/run.sh` adds Aratu's app to it.

- **Aratu**, `bench/rivals/desktop`
- **AppKit**, a `NSTableView` of views, and **SwiftUI**, a `LazyVStack`; both of the suite

Three rounds, medians. Aratu and AppKit are from one run and SwiftUI from another of the same day,
where AppKit took 167.4 ms to start, 44.2 MB and 2,859.5 ms to scroll.

| | Aratu | AppKit | SwiftUI |
| --- | ---: | ---: | ---: |
| Start, up to the first frame with rows, ms | **161.6** | 181.3 | 178.1 |
| Memory (footprint), MB | **37.0** | 43.1 | 45.2 |
| The same after scrolling, MB | **38.4** | 45.8 | 48.1 |
| Processor time to scroll 40,000 points in 10 s, ms | **456.7** | 2,634.9 | 2,747.2 |
| Processor time for 1,000 changes of a counter in each row, ms | **323.8** | 1,236.1 | 1,668.5 |
| Mounting 2,000 rows, ms | **8.4** | 216.9 | 195.7 |
| Taking them out, ms | **5.6** | 113.3 | 61.8 |
| Processor time of 10 s at rest, ms | **8.7** | 23.2 | 6.9 |
| Frames a second while scrolling | 120.1 | 120.0 | 120.0 |
| The app on disk, MB | 2.41 | **0.19** | 0.23 |

- At rest SwiftUI took less than Aratu. Its 20.8 ms were over 30 s, and are a third here.
- The app is larger, for the framework is inside of it and the others' is in the system.
- One frame of Aratu's was late in 30 s of scrolling, by 2.9 ms, and seven of AppKit's.
- NitroUI 0.4.0 and GPUI 0.2.2 ran beside them on the same day, and their raw results were not kept.
  They took 1,886.8 and 2,514.5 ms of processor time to scroll, 101.6 and 102.5 MB, 297.8 and
  173.4 ms to start, and 83.8 and 74.8 ms to mount the rows.

## 2026-12-24

The same machine, with nobody at it, and commit `31b7e35`: the profile `full`, three rounds,
medians, all four in one run.

| | Aratu | AppKit | SwiftUI, `LazyVStack` | SwiftUI, `List` |
| --- | ---: | ---: | ---: | ---: |
| Start, up to the first frame with rows, ms | **147.5** | 160.2 | 162.6 | 187.7 |
| Memory (footprint), MB | **37.6** | 44.0 | 45.0 | 65.9 |
| The same after scrolling, MB | **39.7** | 46.6 | 47.8 | 150.0 |
| Processor time to scroll 40,000 points in 10 s, ms | **525** | 3,100 | 2,711 | 3,697 |
| Processor time for 1,000 changes of a counter in each row, ms | **300** | 1,204 | 1,807 | 1,671 |
| Mounting 2,000 rows, ms | **8.4** | 216.8 | 191.2 | 208.4 |
| Taking them out, ms | **5.9** | 116.8 | 64.1 | 81.8 |
| Processor time of 30 s at rest, ms | **5.0** | 11.8 | 12.0 | 11.1 |
| Late frames in 30 s of scrolling | 0 | 0 | 0 | 2 |
| The app on disk, MB | 2.68 | **0.19** | 0.23 | 0.23 |
