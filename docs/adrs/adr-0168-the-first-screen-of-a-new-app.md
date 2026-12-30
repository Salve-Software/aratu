# ADR-0168: The First Screen of a New App

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

`aratu new` made a screen with its name, a count and a button in the colors of the theme. It said nothing of Aratu,
whose point is how little of a frame it takes, and it looked like the first screen of any framework. Aratu has a brand
since 2026-12-30: a claw that snaps, whose finger leaves a fan of twenty blades, each a frame at 120 Hz (`assets/`).

An app had no way to know what its frames took. `run_with` tells it to a closure that belongs to the window: after a
save the code that runs is new, and that closure is still the old one.

## Decision

**The claw snaps, and the screen says what that took.** It opens with a roll of five quick snaps and a hard one, and
does it again when the claw or the button is tapped. The finger leaves blades behind that light up, and fade to those
of the logo. Under it are the rate, a bar and a line: 0.1 ms of work in the 8.3 ms of a frame.

**The rate stops at 120,** which is what a frame is made for here (ADR-0075). It is that of the frames that the app has
ready, by the mean of what they took in the last snap. So a phone that cannot keep up shows less, and a simulator, whose
screen has 60 Hz, does not hide what the app does.

**`last_frame_time()` tells what the last frame took,** without the wait for the screen. Any part of an app may ask it.
There is none in a test, and a session that is played again has the times of the first run (ADR-0133).

**All of it is in `src/welcome.rs` and its folder,** and `src/lib.rs` only calls it. An app puts its own screen there
and deletes them. `AGENTS.md` says so, as most apps are written by an agent (ADR-0118), and a test of the tool looks
that a new project gets each file of `examples/starter`.

## Alternatives Considered

- **The count of the frames that the screen showed.** It said 60 on the simulator, where most look first, and 52 when
  the computer was busy.
- **Frames that do not wait for the screen.** One was made right after another for the time of a snap. On an M4 with
  macOS 26.6.2, in a release build, there were 18,570 in 172 ms: 2 µs of Aratu for each, and 7 µs for Core Animation to
  take it. With the transaction held back those 7 became 1, so each had really been handed over. But a rate of 95,000
  tells nobody anything, and it needed a loop in the shell that nothing else does.
- **Claws that divide with each tap,** up to 256 that snap in waves. It showed more work, 2,374 frames a second for all
  of them, and hid the claw.
- **A blade for each frame that the app had drawn.** With 60 Hz there are ten, and it was not the claw of the logo.
- **The count and the button as before,** in the colors of the brand. It is less to delete, and it still looks like the
  first screen of any framework.

## Consequences

### Positive

- The first thing that somebody sees of Aratu is what it is for, and it is measured on their own device. On 2026-12-30
  it was 0.1 ms in the simulator with iOS 27.0, and 0.1 to 0.3 ms in the emulator with Android 17, both on an M4. No
  phone was tried.
- An app may show what its frames take, or write it down.

### Negative

- A new app has 380 lines and six drawings that are not its own, until they are deleted.
- It is larger by what reads and paints drawings: 3.89 MB in place of 3.66 for an iPhone, and a library of 4.13 MB in
  place of 3.87 for Android, as it ships. An app that shows no image is as small as before once the screen is gone.
- The rate is not that of the screen. On one with 60 Hz it says 120, as there is work for so many.
- The time is that of the thread of the app. What the system does to put the layers together is not in it.

## Prior Art

- A new app of Expo has screens to throw away too, and a script that does it: `npm run reset-project`, in
  [Next steps](https://docs.expo.dev/get-started/next-steps/). Here they are one file and its folder.
- [`FrameTiming`](https://api.flutter.dev/flutter/dart-ui/FrameTiming-class.html) of Flutter and
  [`FrameMetrics`](https://developer.android.com/reference/android/view/FrameMetrics) of Android tell an app what each
  of its frames took, by a callback. Here any part of the app asks for the last one.

## References

- [ADR-0075](adr-0075-the-displays-highest-rate-while-something-moves.md), [ADR-0118](adr-0118-an-agent-writes-an-app-without-the-sources.md),
  [ADR-0133](adr-0133-a-session-that-is-played-again.md), [ADR-0155](adr-0155-a-frame-that-became-dearer-fails.md)
- `examples/starter/src/welcome.rs`, `crates/aratu-ui/src/frame_time.rs`, `crates/aratu-cli/src/new.rs`
