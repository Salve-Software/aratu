# ADR-0034: Animations baked into the scene

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-26
**Version:** 1.6

---

## Context

An animation moved a signal on every frame: the effects that read it ran, the panes were placed and
the backend was told (ADR-0012, ADR-0021). A transition between two screens cost 30 ms of CPU, and
anything long on the main thread, such as building a screen or parsing an answer, stopped the
motion where it was. Core Animation and Android's `RenderThread` do not stop: the app says where a
layer is going, and something else takes it there.

Aratu cannot say it that way directly. What an app writes is a closure over signals:
`slide(move || [1.0 - shown() - 0.3 * covered(), 0.0])`. It is any function, and says nothing of
where it will be later.

## Decision

**The closure is a function of the animated signals, and where they will be is known.** Easing and
springs are closed-form functions of time. So the whole way can be worked out when the animation
starts: put the signals where they will be at each step, read the closures, place the panes, and
keep the placements. That is baking.

**The scene plays tracks.** `Track` is a list of placements (offset, transform, opacity and clip) a
120th of a second apart, from an instant on. `Scene::play` sends a layer along one; the layer's own
placement is already the last. Pointers find a layer where its track has it at that instant.

- Core Animation takes a track whole, as a keyframe animation per property that changes, and asks
  for 120 frames a second where the display can give them. It is told in stretches, each a cubic in
  time fitted by least squares and at most a quarter of a pixel from the placements: a timing
  function with its handles at one and two thirds of the time is exactly that. A spring takes six.
- The GPU backends place the layer at each frame they draw. They ask for frames until the track
  ends, and no app code runs in them.

**Only motion is baked.** After each frame the host looks at what reads each animated signal
(`Signal::readers`). Those read by the `offset`, `opacity`, `scale`, `rotation` or `slide` of
mounted elements, and by nothing else, are baked together. If a text, a layout property, a memo or
an effect of the app reads one, or if one moves and paints, everything stays on frames, as before.
So do animations of more than 64 panes, without those that are hidden, which have no track
(ADR-0120). One over five seconds is played in pieces, until version 1.4 on frames (ADR-0107).

**Loops are worked out for one turn, and played over and over** (version 1.6). A spinner goes by the
same places again and again. If all that moves are loops, and they are all where they were after a whole
number of steps, only those steps are worked out. Loops of 0.8 s and 1.2 s meet after 288 steps. The
track says that it repeats, and starts again whenever it is at its last place. The app sleeps for an
hour, as for loops out of sight. In version 1.5 the turn was copied until it filled five seconds, and
the app woke to send the next five.

- A turn begins where the first of the loops starts again. Its last place is the end of that loop and
  its first the start, so the jump between them is not shown half way.
- Loops may not stray from the clock by more than a tenth of a step in that hour. Those that would, those
  that never meet within five seconds and those beside something else that moves are played in pieces of
  five seconds.
- iOS drops the animations of an app that is out of sight. When it is back, all is sent again.

**What only paints goes on beside the tracks** (version 1.3). A row that was tapped lights up and
fades for a while, and until then the page that it opened was moved in frames too. The effects of
colors, borders, gradients and shadows have a mark that says what they are. An animation that
nothing else reads takes its frames, and does not hold back the others.

**Anything that changes takes it back.** A change of layout, a finger that goes down or a wheel that
turns, or a signal aimed elsewhere thaws the animation: signals and panes go to where they show at
that instant, and the change goes on from there. If nothing else is asking for frames, the rest is
baked again at the end of the same frame. Whoever reads an animated signal in between finds it
where it shows.

**The app sleeps until the end**, when it is woken once to notify what reads the signals and to
run what was waiting, such as unmounting the screen that left.

**A track is sent only if some of it is seen.** The baked placements tell whether what a pane
carries is ever inside its clip and the window. If not, its layer stays at the first placement: no
frame is drawn, and the app still wakes at the end. When all that runs are loops out of sight, it
wakes after an hour rather than every five seconds. Scrolling takes the animations back, so a loop
comes into sight where its time has it.

## Alternatives Considered

- **A render thread that evaluates the animations.** It would serve every backend, but Core
  Animation is one already on Apple systems, in another process. Tracks are what such a thread
  would need to be given, so it remains the way to go on Android.
- **An animation API apart from signals**, with its own values and drivers, as React Native's
  `Animated` or the shared values of Reanimated. The app has to choose between two worlds, and what
  can be animated in the good one is limited. Here the same code gets the compositor when it can.
- **Handing Core Animation its own springs.** Exact and small, for a value that maps to one
  property. A closure that clamps or combines signals does not.
- **Every placement as a keyframe**, until version 1.0: about a hundred objects for each property
  of each layer, 0.4 to 1.6 ms in the frame that starts a transition of seven layers. With
  straight lines in place of cubics a spring still needs 43 of its 97 placements.
- **Compiling the closures** to expressions the compositor could evaluate. More than sampling them
  gives, for a language of its own.

## Consequences

Opening and closing messages in `examples/mail` every 0.7 s, for 8.4 s (MacBook M4, macOS 26.6.2,
`--release`, two interleaved runs):

| | Every frame | Baked |
| --- | ---: | ---: |
| Process CPU | 355 (290 to 420) ms | 70 (70 to 70) ms |
| Per transition | 29.6 ms | 5.8 ms |

`examples/components` with its spinner below the fold (Pixel 10 emulator, Android 17): 49 frames a
second at rest before version 1.2, and none after it.

A tapped row of `examples/components` that opens a page, on the Android 17 emulator at 120 Hz
(medians of 9, interleaved):

| | Until version 1.2 | Beside the color |
| --- | ---: | ---: |
| Processor time, all threads | 48 ms | 36 ms |
| New buffers (ADR-0078) | 19 | 7 |
| Frames that took over 4 ms to draw | 5 | 1 |

The plan of ten spinners of a second takes 1.0 million instructions, 1.2 million in version 1.5 and
4.9 before. It is made again after each touch and each change of the layout, and no more every five
seconds, which was 15 million a minute. The track of each has 121 places in place of 600.

Fitting a spring of 97 placements takes 4 µs. In the frame that starts a transition of seven layers,
0.1 to 0.5 ms go to its tracks, with the caches cold.

Most of what is left is building and laying out the screen that comes in. A test holds the app still
after one sync and finds the layer further on each time the compositor draws. The transitions
were looked at frame by frame in recordings of the iOS 27.0 simulator and the Android 17
emulator.

On the way, positions are not rounded to pixels, so slow ends do not step; at rest they are.

Coasting and elastic edges are told ahead too, with the rows they need (ADR-0036). On Android a
thread apart plays the tracks (ADR-0037). In scenes the adaptive backend draws with Metal, and on
the desktop through wgpu, a busy main thread still stops the motion. A track that is taken back
starts again from where the app reckons it is, which is a frame or two ahead of what the display
shows.

## Prior Art

- [Using Native Driver for Animated](https://reactnative.dev/blog/2017/02/14/using-native-driver-for-animated),
  by React Native: an animation that is told whole before it starts goes on while the app is busy.
  There an app writes it with values apart from its state, and here with its signals.
- [`CAKeyframeAnimation`](https://developer.apple.com/documentation/quartzcore/cakeyframeanimation),
  which plays a track on Apple systems.

## References

- [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md), [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0120](adr-0120-only-the-panes-that-move-are-placed.md)
- `crates/aratu-scene/src/track.rs`, `crates/aratu-ui/src/host/baking.rs`,
  `crates/aratu-metal/src/tracks.rs`
