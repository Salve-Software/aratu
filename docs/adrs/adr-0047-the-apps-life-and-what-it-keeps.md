# ADR-0047: The app's life, and what it keeps when the system ends it

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.1

---

## Context

An app did not know whether it was in front or out of sight. It could not pause what only matters on
the screen, save a draft as the user leaves, or give memory back, and the systems expect all three:
iOS ends apps that hold too much in the background, and Android ends their processes whenever it
needs the memory, then starts them again when the user comes back, expecting the screen as it was.
What a user had written was lost each time.

## Decision

**Where the app stands is a signal.** `life()` reads it, as `safe_area()` reads the insets:
`Active`, in front and taking input; `Inactive`, in sight and not taking it; `Hidden`, out of sight.
The shells tell it from what each system says:

| | Active | Inactive | Hidden |
| --- | --- | --- | --- |
| iOS, the scene | did become active | will resign active, will enter foreground | did enter background |
| Android, the activity | resume | start, pause | stop |
| Desktop, the window | focused | not focused | occluded |

Android stops an activity after its window is gone, so the shell tells the app with the last view it
had. **Out of sight, or short of memory** (iOS's memory warning, Android's `onLowMemory`), the app
lets go of the images no element shows.

**Texts are kept by the system.** `saved(key, initial)` is a signal like any other, that the system
keeps while the app is out of sight and gives back if it ends the process: as the activity's saved
state on Android, and as the scene's state restoration activity on iOS, an `NSUserActivity` with the
bytes in its information. It belongs to the screen that made it and goes with it, so only what is on
screen is kept. The keys and texts are written one after the other, each after its length, behind a
byte that says how.

## Alternatives Considered

- **Callbacks** (`on_background`, `on_save`). One more way to hear a change; a signal is read by the
  closures that already redraw, and an effect hears it as it hears anything else.
- **Values of any type**, through serde. A dependency in every app for what most keep as text: a
  draft, an id, a position, which the app turns into text as it likes.
- **Saving all signals**, as some tools do. What is worth keeping is the app's to say; the rest is
  made again by the screen.
- **A file of our own.** It would outlive a user who closes the app on purpose, which the systems'
  state does not; and it is written whether or not the system ends the app.
- **The Java side for Android's state**, in `onSaveInstanceState`. The activity's saved state
  already reaches the app's thread, with the main thread waiting for it.

## Consequences

On the Android 17 emulator, the activity's events came as the table says, out of sight with the
window already gone, and the app let go of its spare images there. In `examples/form`, a name and a
message were written, the app was sent home and its process ended with `am kill`: the new process
showed both. On the iOS 27.0 simulator the scene came in as inactive and then active; going out of
sight and the restoration activity were not checked there, as the device tool could not reach the
simulator.

Android's `StateSaver::store` asks for bytes that live as long as the event, though it copies them;
`aratu-android` hands them over under a `SAFETY` that cites the copy, in android-activity 0.6.2.
Only texts are kept, and a key asked for twice keeps the last signal. Since version 1.1 Android's
`onTrimMemory` is heard as well, from the level of running low on; sent by `am send-trim-memory`,
the app let go of its spare images.

## References

- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md),
  [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0033](adr-0033-an-android-shell-of-our-own.md)
- `crates/aratu-ui/src/saved.rs`, `crates/aratu-shell/src/android.rs`,
  `crates/aratu-shell/src/ios.rs`, `crates/aratu-metal/src/uikit.rs`
