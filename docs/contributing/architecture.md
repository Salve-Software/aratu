# Architecture

A UI framework in Rust that owns the whole screen. Main boundary: **the scene does not know how it
is shown, and a backend does not know about the app.**

```
crates/aratu-scene     what is on screen, in columns, and what changed
crates/aratu-reactive  signals, memos, effects
crates/aratu-text      shaping, line breaking, glyphs rasterized into the scene's atlas
crates/aratu-image     PNG and JPEG decoded to premultiplied RGBA on worker threads
crates/aratu-layout    flexbox: boxes, their styles and their answers in columns; no dependency
crates/aratu-ui        elements, layout, reactive properties on top of the scene
crates/aratu-render    the backend contract and its conformance tests; no GPU code
crates/aratu-metal     Apple backends: Metal, IOSurface, compositor layers; UIKit host; `unsafe`
crates/aratu-vulkan    Vulkan backend, for Android; `unsafe`
crates/aratu-wgpu      wgpu backend for the other platforms
crates/aratu-android   the Android activity, in Java, the bridge to it over JNI, vsync; `unsafe`
crates/aratu-shell     platform: window, input, when to draw
examples/              demo apps, which are also benchmark scenarios
bench/                 native arms and measurement scripts
docs/adrs/             decisions
docs/benchmarks/       measured numbers
```

Dependencies go in one direction only: `aratu-scene` ← `aratu-render` ← backends and `aratu-android`
← `aratu-shell` ← `aratu-ui` ← app. `aratu-reactive`, `aratu-text`, `aratu-image` and
`aratu-layout` depend on nothing above the scene.

## Where each thing lives

- Data the screen shows → column in `aratu-scene`
- Everything that calls wgpu → `aratu-wgpu`
- Everything that calls Metal, Core Animation, Core Text or IOSurface → `aratu-metal`
- Everything that calls Vulkan → `aratu-vulkan`
- Everything that calls Java or the NDK, or is Java → `aratu-android`
- Everything that calls winit → `aratu-shell`
- What every backend must do → `aratu-render`, as a trait method or a conformance case
- Shader → file next to the module that uses it, embedded at build time
- Example → `examples/<name>/`, with the app in `lib.rs` and the arguments in `main.rs`
- Native benchmark arm → `bench/<platform>/<arm>/`
- Measured number → `docs/benchmarks/`

## Maintenance rules

- **The scene does not depend on any backend.** It is the part that will become a snapshot on disk,
  cross threads and run in tests without a GPU (ADR-0002).
- **Slots are stable, and slot order is paint order within the layer.** A quad never changes slots,
  and the free one nearest the start is taken first (ADR-0002, ADR-0013).
- **A free slot is an empty rect.** The vertex shader collapses any quad with zero width or height.
  Do not use an empty rect to hide a live element and expect it to still respond to touch.
- **A backend follows the size of the change.** It reads dirty pages and touches only what they
  name, whether that means uploading 64 rects or updating one compositor layer (ADR-0002, ADR-0009).
- **Two columns, never one.** Position changes often and style rarely; together, every move would
  re-upload the style (ADR-0002). On Vulkan all layers share the two columns, each in a range of
  slots (ADR-0039).
- **Moving the layer is a uniform, not a rect.** Scroll, pan, fade, scale and rotation go through
  the layer's uniform: 48 bytes, whatever the number of quads. On Vulkan they are constants of its
  draws, and take no memory (ADR-0039).
- **Gamma-space blending.** The render target has no sRGB suffix, in the window and offscreen alike,
  so colors match UIKit, Android and browsers (ADR-0003).
- **Shaders compile in `QuadRenderer::new`.** No pipeline is created during a frame.
- **wgpu and winit are the starting point.** Each is confined to one crate, so replacing them does
  not leak (ADR-0004). On Apple platforms and Android wgpu is already replaced (ADR-0005, ADR-0009,
  ADR-0039), and winit runs only the desktop (ADR-0011, ADR-0033).
- **A frame's buffers belong to the GPU until it is done.** What is written for the next frame goes
  elsewhere, or waits (ADR-0005). On Vulkan what goes is `retire`d with the last frame that used it
  (ADR-0039). An atlas whose glyphs moved is another texture (ADR-0031). Texels the compositor may
  be reading are written past a `Fence` (ADR-0035).
- **Vulkan gives memory as it was found.** What a shader can sample is written or cleared first.
- **Only what is near sight is in the scene.** Inside a scroll element, texts come and go by rows
  and images whole, as its lit region moves (ADR-0040). What places a text or an image says so with
  `place_thing`; it does not put it in the scene itself.
- **An edit costs what it changed.** A paragraph names the rows that are others, and the rest keeps
  its slots (ADR-0023).
- **A change of layout goes up only while the answers change.** A box that changed is asked again
  what its parent had asked; if it says the same, only it is laid out (ADR-0054).
- **The layout tree has the only links between nodes.** The host asks it for parents and children,
  and keeps no copy (ADR-0054).
- **What moves ahead of time moves by itself.** An animation whose signals only motion reads, or a
  list that coasts, goes to the scene as tracks, and the app sleeps until it ends or needs rows
  (ADR-0034, ADR-0036). Whatever changes a pane thaws them first.
- **Transitions are numbers, not layout.** What moves or fades is a pane, placed by its uniform;
  a screen that is covered is faded out, which backends skip (ADR-0032).
- **What the platform has over text is asked of it.** A field says where a menu and a loupe go, and
  the shell passes it on; the actions are done in the native field that mirrors it (ADR-0041).
- **On Android the app does not draw.** Its thread tells the scene, under a short lock, and another
  one, which outlives the window, draws and plays the tracks (ADR-0037). A frame needs nothing from
  the scene.
- **Frames are paced by the display's refresh.** Where a display link exists, the shell asks for a
  frame on its tick and pauses it when nobody wants one.
- **The shell starts the frame in the backend before calling the app.** That way the state is read
  as late as possible before it reaches the screen.
- **The report separates the first frame from steady state.** The first one uploads the whole scene;
  mixing the two hides the startup cost and inflates the p99.
- **Examples are benchmark scenarios.** Every example accepts `--auto --frames N` and prints the
  report, so the same scripted sequence runs in the native arms.
