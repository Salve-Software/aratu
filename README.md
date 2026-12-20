# Aratu

A mobile UI framework in Rust, from engine to app, built to beat native in benchmarks.

The aratu is a crab of the Brazilian mangroves, known for its agility. Rust's mascot is also a crab.

<img src="docs/assets/tiles.png" width="300" alt="Screen of the tiles example: title, counter and a grid of tiles">

## Status

Early prototype. It already builds screens with layout, text and touch, and has
already been measured against AppKit on the Mac. It does not run on iOS 27 yet, has not been
measured on a phone, and lacks almost everything a real app needs: lists, images, keyboard,
accessibility. Progress is in [`docs/ROADMAP.md`](docs/ROADMAP.md).

What works today:

- retained columnar scene, which knows what changed since the last frame
- rectangles with rounded corners and a border, drawn on the GPU with an SDF
- one draw call per layer, from buffers that persist across frames
- direct Metal backend on macOS and iOS, and wgpu on the other platforms
- on macOS, presentation through `IOSurface` paced by the display link, without `CAMetalLayer`
- fine-grained signals, flexbox layout and elements with reactive properties
- text: shaping, line breaking and glyphs drawn from an atlas on the GPU
- on-demand drawing: with a static screen, the process sleeps

## Running

Requires stable Rust (1.95 or newer).

```sh
cargo run -p tiles --release                              # tap a tile
cargo run -p rects --release                              # drag a quad; scroll to move everything
cargo run -p rects --release -- --auto --frames 600       # benchmark: prints the report
cargo run -p rects -- --screenshot quads.png              # one frame, without opening a window
cargo test --workspace
python3 bench/run.py                                      # compares against AppKit
```

## A component

```rust
fn tile(on: Signal<bool>) -> Element {
    row()
        .size(44.0, 44.0)
        .radius(10.0)
        .background(move || if on.get() { LIT } else { DIM })
        .on_tap(move || on.update(|lit| *lit = !*lit))
}

fn counter(lit: Memo<usize>, total: usize) -> Element {
    text(move || format!("{} of {total} lit", lit.get())).font_size(14.0)
}
```

Each function runs once, when the screen is mounted. When a signal changes, only the closure that
read it runs: the color of that tile, the text of that counter. The rest of the screen is not
touched.

## Against native

Measured on a MacBook M4 against AppKit `CALayer` apps, 600 frames at 120 Hz. It is a signal, not a
verdict: one Mac, no phone yet. Method, raw data and where we lose are in
[`docs/benchmarks/`](docs/benchmarks).

| Element screen (`tiles`), 8 tiles and one text changing per frame | Aratu  | AppKit |
| ----------------------------------------------------------------- | -----: | -----: |
| 180 tiles: time to first frame                                    | 104 ms | 119 ms |
| 180 tiles: main-thread work per frame, p50                        | 227 µs | 345 µs |
| 180 tiles: process CPU                                            | 0.54 s | 0.36 s |
| 1,800 tiles: main-thread work per frame, p50                      | 280 µs | 726 µs |
| 1,800 tiles: process CPU                                          | 0.55 s | 0.59 s |
| Peak memory                                                       | 96 MB  | 17 MB  |

| Loose quads (`rects`): 100,000 in the scene, 1,000 moving per frame | Aratu  | AppKit |
| ------------------------------------------------------------------- | -----: | -----: |
| Time to first frame                                                 | 106 ms | 700 ms |
| Main-thread work per frame, p50                                     | 147 µs | 7.2 ms |
| Process CPU                                                         | 0.50 s | 4.97 s |
| Late frames                                                         | 1      | 46     |

Where Aratu still loses: on memory, and on process CPU on small screens where almost nothing
changes. Both come from drawing its own window on the GPU: every frame submits a render pass,
something a `CALayer` app leaves to the WindowServer.
[ADR-0009](docs/adrs/adr-0009-presenting-through-compositor-layers.md) records what has already been
done against it and what is left to try.

## Inside

| Crate            | Role                                                       |
| ---------------- | ---------------------------------------------------------- |
| `aratu-scene`    | what is on screen, in columns, and what changed            |
| `aratu-reactive` | signals, memos and effects                                 |
| `aratu-ui`       | elements, layout and reactive properties                   |
| `aratu-text`     | shaping and rasterization of glyphs into the scene's atlas |
| `aratu-render`   | the contract of a GPU backend and the pixel tests          |
| `aratu-metal`    | Metal backend: shared buffers written in place             |
| `aratu-wgpu`     | wgpu backend, for the other platforms                      |
| `aratu-shell`    | window, input and the decision of when to draw             |

The decisions are in [`docs/adrs/`](docs/adrs), and the code conventions in
[`docs/contributing/`](docs/contributing).
