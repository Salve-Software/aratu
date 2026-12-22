# Architecture

A UI framework in Rust that owns the whole screen. Main boundary: **the scene does not know how it
is shown, and a backend does not know about the app.**

```
crates/aratu-scene     what is on screen, in columns, and what changed
crates/aratu-reactive  signals, memos, effects
crates/aratu-fonts     font files, mapped into memory, and what a platform is asked about them;
                       `unsafe` in one call
crates/aratu-vector    shapes: outlines, strokes, SVG and gradients, drawn as coverage
crates/aratu-net       what is asked over HTTP and answered, and the tests of whoever does it
crates/aratu-text      shaping, line breaking, glyphs rasterized into the scene's atlas
crates/aratu-image     PNG, SVG and JPEG decoded to premultiplied RGBA on worker threads
crates/aratu-layout    flexbox: boxes, their styles and their answers in columns; no dependency
crates/aratu-ui        elements, layout, reactive properties on top of the scene
crates/aratu-render    the renderer of every GPU, its shaders, what changed in a scene as a message,
                       the contract with the shell and its conformance tests; calls no GPU
crates/aratu-metal     Apple: Metal, IOSurface, compositor layers; UIKit and AppKit hosts; `unsafe`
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
`aratu-layout` depend on nothing above the scene. `aratu-fonts` depends on none of them, and
`aratu-text`, `aratu-metal`, `aratu-android` and `aratu-shell` on it. `aratu-vector` depends on
nothing, and `aratu-fonts`, `aratu-text` and `aratu-image` on it. `aratu-net` depends on nothing, and
`aratu-metal`, `aratu-android`, `aratu-shell` and `aratu-ui` on it.

## Where each thing lives

- Data the screen shows → column in `aratu-scene`
- Everything that calls wgpu → `aratu-wgpu`
- Everything that calls Metal, Core Animation, Core Text, IOSurface, UIKit or AppKit → `aratu-metal`
- Everything that calls Vulkan → `aratu-vulkan`
- Everything that calls Java or the NDK, or is Java → `aratu-android`
- Everything that calls winit → `aratu-shell`
- What every backend must do → `aratu-render`, as a trait method or a conformance case
- What a platform knows of fonts and we do not → a function of `aratu_fonts::Platform`
- What sends a request over HTTP → an `aratu_net::Sender`, in the crate of its system
- What is drawn, and how → `aratu-render`: `Renderer`, `Looks` and the shaders, in WGSL
- How a GPU's API does it → the traits `Gpu` and `Pass`, in the crate of that API
- Example → `examples/<name>/`, with the app in `lib.rs` and the arguments in `main.rs`
- Native benchmark arm → `bench/<platform>/<arm>/`
- Measured number → `docs/benchmarks/`

## Maintenance rules

- **The scene does not depend on any backend.** It is the part that will become a snapshot on disk,
  cross threads and run in tests without a GPU (ADR-0002).
- **Slots are stable, and slot order is paint order within the layer.** A quad never changes slots,
  and the free one nearest the start is taken first (ADR-0002, ADR-0013).
- **A free slot is an empty rect.** The vertex shader collapses a quad with zero width or height, but
  for one with either in a layer that is stretched (ADR-0042).
  Do not use an empty rect to hide a live element and expect it to still respond to touch.
- **A backend follows the size of the change.** It reads dirty pages and touches only what they
  name, whether that means uploading 64 rects or updating one compositor layer (ADR-0002, ADR-0009).
- **Two columns, never one.** Position changes often and style rarely; together, every move would
  re-upload the style (ADR-0002). On the GPU all layers share the two columns, each in a range of
  slots (ADR-0039, ADR-0060).
- **Moving the layer is not moving rects.** Scroll, pan, fade, scale and rotation are constants of the
  layer's draws: 40 bytes, whatever the number of quads (ADR-0039, ADR-0060).
- **Gamma-space blending.** The render target has no sRGB suffix, in the window and offscreen alike,
  so colors match UIKit, Android and browsers (ADR-0003).
- **One renderer, one module of shaders.** What a backend adds is calls. A gain that only one API can
  have goes in the crate of that API (ADR-0060).
- **Shaders compile in `QuadRenderer::new`.** No pipeline is created during a frame.
- **wgpu and winit are the starting point.** Each is confined to one crate, so replacing them does
  not leak (ADR-0004). On Apple platforms and Android wgpu is already replaced (ADR-0005, ADR-0009,
  ADR-0039), and winit runs only Linux and Windows (ADR-0011, ADR-0033, ADR-0055).
- **A frame's buffers belong to the GPU until it is done.** What is written for the next frame goes
  to a buffer that the next frame copies from before its pass (ADR-0057, ADR-0060), and what is gone
  is `retire`d with the last frame that used it. An atlas whose glyphs moved is another texture
  (ADR-0031). Texels the compositor may be reading are written past a `Fence` (ADR-0035).
- **Vulkan gives memory as it was found.** What a shader can sample is written or cleared first.
- **Only what is near sight is in the scene.** Inside a scroll element, texts come and go by rows
  and images whole, as its lit region moves (ADR-0040). What places a text or an image says so with
  `place_thing`; it does not put it in the scene itself.
- **Every text is made of cached words.** A word is shaped once for each font, weight and optical
  size, whichever way it runs, and a paragraph copies its glyphs (ADR-0023, ADR-0059).
- **Glyphs stay in the order of the text.** Only placing a row, or a question about a caret in it,
  puts them in the order they are seen in (ADR-0059).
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
- **What UIKit and AppKit have in common is asked of one trait.** `host::Host` is what both sides
  call; the shell implements it once (ADR-0055).
- **What the platform has over text is asked of it.** A field says where a menu and a loupe go, and
  the shell passes it on; the actions are done in the native field that mirrors it (ADR-0041).
- **On Android the app does not draw.** Its thread tells what changed in the scene in a message and
  calls no driver (ADR-0057). Another one, which starts with the process and outlives the window,
  owns all that is on the GPU, draws and plays the tracks (ADR-0037). A frame needs nothing from the
  scene.
- **A box is drawn by what shows of it.** `Looks` picks the simplest shader that draws it, starts the
  frame after what covers it, and leaves out what a later box hides. Its choice may cost time and
  never shows: the shader checks what hides what (ADR-0056).
- **Frames are paced by the display's refresh.** Where a display link exists, the shell asks for a
  frame on its tick and pauses it when nobody wants one.
- **The shell starts the frame in the backend before calling the app.** That way the state is read
  as late as possible before it reaches the screen.
- **The report separates the first frame from steady state.** The first one uploads the whole scene;
  mixing the two hides the startup cost and inflates the p99.
- **Examples are benchmark scenarios.** Every example accepts `--auto --frames N` and prints the
  report, so the same scripted sequence runs in the native arms.
