# ADR-0043: A frame at once after a rest

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-24
**Version:** 1.2

---

## Context

On Apple systems every frame waited for a `CADisplayLink`, which is paused while nothing changes.
While it ticks that costs nothing: UIKit delivers a touch right before the link fires, and the frame
is over 0.1 ms after the event. After a rest it does cost. A paused link takes one to four refreshes
to tick again, so the first thing the user does, a button that darkens or a list that starts to
move, waited for 17 to 67 ms on the iOS simulator. A `UIView` changed in the same event would be on
the screen first.

Waking the link is also work: on macOS some 1.3 ms of CPU for each change of `examples/cards`, more
than laying out its sixty cards.

## Decision

A frame asked for while the link is at rest begins in the event that asks for it, or in the timer.
The transaction it makes goes out at the end of the same turn of the run loop, as a view's would.

At most one begins every half refresh: a second event in that time is put off by a timer until then,
as more frames than the display shows would be wasted. The link gives the length of a refresh, and
until it has ticked the screen does (version 1.2). Every display was taken for one of 60 Hz, and at
120 a timer put off each second touch.

The link is for frames that follow one another. When a frame says more come, it is started, and a
timer brings the next until it ticks. When it ticks, frames wait for it: it comes right after the
events.

Nothing begins by itself while nobody can see the window, by its occlusion on macOS and the
application's state on iOS. The link does not tick then either.

**Android (version 1.1).** A frame asked for 40 ms or more after the last one began is drawn as soon
as the loop is through with what it heard, and the ones that follow with the display's vsync. The
compositor collects at a fixed point of each refresh, so a frame begun with a vsync has to wait for
the one after it, and one begun as the touch arrives is often in time for the next.

Touches come as the panel samples them since version 1.2, and what draws the way of a finger begins
its frames right before they are collected (ADR-0084).

## Alternatives Considered

- **Keeping the link awake** for a while after a frame, or while a finger is down. It helps the
  second event and not the first, and an app that changes something every second would never let it
  rest.
- **A frame for every event**, with no spacing. What UIKit does, but there a second change of a view
  costs little, and here it is a frame. A mouse sends up to a thousand events a second.
- **`UIUpdateLink`** with low latency events. For frames that follow one another, and from iOS 18.

## Consequences

On the iOS simulator, `mail` dragged slowly twelve times with a rest between, from the event that
asks for a frame to the end of it, 380 to 405 frames:

| | Before | After |
| --- | ---: | ---: |
| Median, ms | 0.07 | 0.05 |
| 95th percentile, ms | 0.5 | 3.2 |
| The most, ms | 17.9 to 32.9 | 7.5 to 9.3 |

The events of a simulated finger come unevenly, and the ones less than half a refresh after a frame
are those of the 95th percentile. In an earlier run the first frame after a rest took up to 67 ms.

Process CPU on macOS (MacBook M4, `--release`, three interleaved runs of 14 s, ms a second):

| | Before | After |
| --- | ---: | ---: |
| `mail --auto`, a message opened or closed every 0.7 s | 4.3 (4.3 to 5.0) | 3.6 (2.9 to 3.6) |
| `mail --auto --fling 3000` | 2.9 (2.1 to 2.9) | 2.1 (1.4 to 2.1) |
| `article --auto --fling 3000` | 2.9 (2.9 to 2.9) | 2.1 (1.4 to 2.1) |
| `cards --auto` | 7.9 (7.1 to 7.9) | 6.4 (4.3 to 6.4) |

Scenarios that draw every frame did not change (`list`, `feed` and `tiles` with `--auto`).

On the Android 17 emulator, `form`'s button held for 90 ms and let go sixteen times with a rest
between, medians of three interleaved runs each, from when the system says the touch was:

| | With the vsync | At once |
| --- | ---: | ---: |
| To the frame handed over, ms | 36.7, 35.3, 34.3 | 21.4, 22.6, 22.5 |
| To the frame on the screen, ms | 73, 73, 84 | 52, 51, 46 |

Some 18 ms of each are the way of a simulated touch to the app. Views wait for the vsync.

A frame may now begin at any time and not only after a vsync, so what a frame does must not count on
it.

## References

- [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md),
  [ADR-0084](adr-0084-touches-as-they-come.md)
- `crates/aratu-metal/src/clock.rs`, `crates/aratu-shell/src/apple.rs`,
  `crates/aratu-shell/src/frame_pacer.rs`, `crates/aratu-shell/src/android/frames.rs`
