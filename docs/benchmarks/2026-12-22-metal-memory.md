# What Metal holds in memory, and when it lets go

2026-12-22, Apple M4 (10 GPU cores), macOS 26.6.2 (25G83), Swift 6.4, `-O`, Rust `--release`. One
Mac, no phone data.

```sh
swiftc -O -o bench/build/metal-memory bench/macos/metal-memory/main.swift
bench/build/metal-memory --kinds render,copy
cargo test --release -p aratu-metal --test rest
```

## The driver, by kind of command

Footprint in MB of a process that draws a triangle in 64 x 64 pixels, fills 4 KB or runs a compute
shader once.

| Commands | Before | After the first | Two seconds later |
| --- | ---: | ---: | ---: |
| Render | 6.2 | 62.5 | 9.4 |
| Compute | 5.8 | 48.6 | 6.5 |
| Copy | 5.8 | 48.5 | 6.3 |
| Render, then copy | 5.7 | 104.3 | 9.6 |
| Render, compute and copy | 5.9 | 104.6 | 9.3 |

- The driver allocates 20 regions of 2 MB for render passes and 20 more for copies and compute, at
  the first command of each. The size of the work does not matter, and a queue of Metal 4 does the
  same.
- It frees them 1.2 s after the last command of the process, and the next pass then takes 4 to 13 ms.

## Aratu, with frames that overlap

A view of 2,000 by 1,500 pixels with 1,000 or 10,000 boxes, all moving. Until this change, columns
written while the GPU read them went through a copy encoder.

| | Before | After |
| --- | ---: | ---: |
| 1,000 boxes, a frame every 8 ms | 92 | 92 |
| 1,000 boxes, frames that overlap | 142 to 330 | 113 to 128 |
| 10,000 boxes, frames that overlap | 182 to 316 | 127 |
| 10,000 boxes, 1.5 s after they stop | 43 | 47 |

In a real window of 2,400 by 1,600 pixels (`rects`, 1,000 changes a frame) the two versions hold the
same 124 MB: at 120 Hz one frame is done before the next. The driver has 56 of them and the three
surfaces 46.

## Two surfaces instead of three

The compositor lets go of the previous surface 1.4 to 4.3 ms after the next frame starts, 2.9 in the
median. With two surfaces the window holds 109 MB, and either runs at 60 frames a second instead of
120 or starts every frame those milliseconds later. There are still three.

## Which screens pay for it

Peak footprint in MB of 240 frames, with the backend that chooses by itself (ADR-0009).

| Example | On Metal | Peak |
| --- | --- | ---: |
| `list`, 100,000 rows, 60 points a frame | no | 18 |
| `feed`, 1,000 posts, 60 points a frame | no | 23 |
| `article`, 200 paragraphs, 60 points a frame | no | 30 |
| `tiles`, 1,800 tiles, 8 flipping | no | 21 |
| `rects`, 1,000 boxes, 200 changing a frame | no | 18 |
| `rects`, 1,000 boxes, 1,000 changing a frame | yes | 124 |
