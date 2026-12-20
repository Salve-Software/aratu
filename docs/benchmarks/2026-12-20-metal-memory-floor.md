# What the first Metal frame costs in memory

2026-12-20, Apple M4, macOS 26.6.2 (25G83), Swift 6.4, `-O`. One Mac, no phone data.

```sh
swiftc -O -o bench/build/metal-memory bench/macos/metal-memory/main.swift
for side in 64 512 864 2048; do bench/build/metal-memory --side $side; done
```

The probe reads the process's physical footprint after each step: creating the device, the
command queue, a render pipeline from a two-line shader, a private BGRA render target of `side`
pixels square, and each of three frames that clear it and draw one triangle, waiting for each.

## Results

Footprint in MB.

| Side, px | Start | Device | Queue | Pipeline | Target | Frame 1 | Frame 3 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 1.4 | 3.9 | 4.3 | 5.6 | 5.6 | 61.9 | 61.9 |
| 512 | 1.4 | 3.8 | 4.2 | 5.4 | 5.4 | 62.7 | 62.7 |
| 864 | 1.4 | 3.8 | 4.1 | 5.4 | 5.4 | 65.0 | 65.0 |
| 2048 | 1.4 | 3.8 | 4.2 | 5.4 | 5.4 | 81.7 | 81.7 |

## Reading

- The first frame adds about 56 MB whatever the size of its target: 56.3 MB at 64 x 64. The target
  itself shows up in the first frame too, 16.8 MB at 2,048 x 2,048, close to its 16.8 MB of texels.
  Later frames add nothing.
- A queue limited to one or two command buffers, or command buffers that do not retain their
  references, left the first frame's cost within 0.2 MB in a trial run of the same probe.
- `footprint` on `examples/feed` with the surface backend put 49 MB of its 93 MB in "owned
  physical footprint (unmapped) (graphics)", 18 MB in its three window-sized IOSurfaces and 11
  MB in the heap.

An AppKit or UIKit app that draws only through Core Animation submits no Metal work of its own and
never pays this. It is the floor under the gap between the layers path and the Metal path in every
benchmark so far (ADR-0009), and the reason the adaptive backend starts on layers.
